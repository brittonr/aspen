use super::*;

impl<E: SystemExtensionExecutor> Dispatcher<E> {
    // r[impl molten.system_extension.execution_profiles]
    pub fn new(admitted: super::AdmittedManifest, executor: E) -> crate::failures::Result<Self> {
        let actual = executor.execution_profile();
        let expected = admitted.manifest().execution_profile;
        if actual != expected {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension execution profile mismatch: executor={} manifest={}",
                actual.as_str(),
                expected.as_str()
            )));
        }
        debug_assert_eq!(actual, expected);
        debug_assert!(!admitted.manifest_ref().is_empty());
        Ok(Self {
            admitted,
            executor,
            state: super::LifecycleState::absent(),
            usage: super::ResourceUsage::zero(),
            invocation_sequence: FIRST_SEQUENCE,
            event_sequence: FIRST_SEQUENCE,
            semantic_state_ref: None,
            observations: std::collections::BTreeMap::new(),
            execution_binding_refs: Vec::new(),
            evidence: Vec::new(),
            last_lifecycle_ref: None,
        })
    }

    pub fn state(&self) -> &super::LifecycleState {
        &self.state
    }

    // r[impl molten.system_extension.native_host.recovery]
    pub fn from_recovered_state(
        admitted: super::AdmittedManifest,
        executor: E,
        input: RecoveredState,
    ) -> crate::failures::Result<Self> {
        let RecoveredState {
            state,
            usage,
            invocation_sequence,
            event_sequence,
            semantic_state_ref,
            last_lifecycle_ref,
        } = input;
        let actual = executor.execution_profile();
        let expected = admitted.manifest().execution_profile;
        if actual != expected {
            return Err(crate::failures::Failure::invalid_harness(
                "recovered system-extension executor profile mismatch",
            ));
        }
        if state.generation < admitted.manifest().initial_generation || state.phase == super::LifecyclePhase::Absent {
            return Err(crate::failures::Failure::invalid_harness(
                "recovered system-extension state is not compatible with the admitted manifest",
            ));
        }
        if !usage.is_idle() {
            return Err(crate::failures::Failure::invalid_harness(
                "recovered system-extension state contains live resource usage",
            ));
        }
        debug_assert_eq!(actual, expected);
        debug_assert!(usage.is_idle());
        Ok(Self {
            admitted,
            executor,
            state,
            usage,
            invocation_sequence,
            event_sequence,
            semantic_state_ref,
            observations: std::collections::BTreeMap::new(),
            execution_binding_refs: Vec::new(),
            evidence: Vec::new(),
            last_lifecycle_ref,
        })
    }

    pub const fn usage(&self) -> super::ResourceUsage {
        self.usage
    }

    pub fn executor(&self) -> &E {
        &self.executor
    }

    pub fn executor_mut(&mut self) -> &mut E {
        &mut self.executor
    }

    pub const fn invocation_sequence(&self) -> u64 {
        self.invocation_sequence
    }

    pub const fn event_sequence(&self) -> u64 {
        self.event_sequence
    }

    pub fn semantic_state_ref(&self) -> Option<&str> {
        self.semantic_state_ref.as_deref()
    }

    pub fn evidence(&self) -> &[Evidence] {
        &self.evidence
    }

    pub fn manifest(&self) -> &super::AdmittedManifest {
        &self.admitted
    }

    // r[impl molten.system_extension.lifecycle]
    // r[impl molten.system_extension.callbacks]
    pub fn activate(&mut self, logical_tick: u64) -> crate::failures::Result<ActivationArtifacts> {
        let evidence_start = self.evidence.len();
        // A host recovered from a journal that already records installation resumes at admission;
        // every other phase still takes the install transition and is refused if it is illegal.
        if self.state.phase != super::LifecyclePhase::Installed {
            self.apply_simple_transition(super::LifecycleEventKind::Install)?;
        }
        self.apply_simple_transition(super::LifecycleEventKind::Admit)?;
        self.apply_simple_transition(super::LifecycleEventKind::BeginInitialize)?;
        self.invoke_lifecycle_callback(super::CallbackKind::Initialize, None, logical_tick)?
            .require_executed("initialize")?;
        self.apply_simple_transition(super::LifecycleEventKind::InitializeSucceeded)?;
        self.apply_simple_transition(super::LifecycleEventKind::BeginStart)?;
        self.invoke_lifecycle_callback(super::CallbackKind::Start, None, logical_tick)?
            .require_executed("start")?;
        self.apply_simple_transition(super::LifecycleEventKind::StartSucceeded)?;

        let (lifecycle_receipts, callback_receipts) = super::types::collect_artifacts(&self.evidence[evidence_start..]);
        debug_assert_eq!(self.state.phase, super::LifecyclePhase::Running);
        debug_assert!(!lifecycle_receipts.is_empty());
        Ok(ActivationArtifacts {
            lifecycle_receipts,
            callback_receipts,
            status: self.operator_status()?,
        })
    }

    pub fn dispatch_request(
        &mut self,
        payload_ref: &str,
        budget: DispatchBudget,
    ) -> crate::failures::Result<DispatchResult> {
        let event = self.build_event(super::CallbackKind::Request, Some(payload_ref), budget)?;
        self.dispatch(event)
    }

    pub fn dispatch_message(
        &mut self,
        payload_ref: &str,
        budget: DispatchBudget,
    ) -> crate::failures::Result<DispatchResult> {
        let event = self.build_event(super::CallbackKind::Message, Some(payload_ref), budget)?;
        self.dispatch(event)
    }

    // r[impl molten.system_extension.callbacks]
    // r[impl molten.system_extension.typed_effects]
    // r[impl molten.system_extension.backpressure]
    pub fn dispatch(&mut self, event: super::CallbackEvent) -> crate::failures::Result<DispatchResult> {
        self.ensure_evidence_capacity(CALLBACK_FAILURE_EVIDENCE_ITEMS)?;
        let plan = super::plan_callback_dispatch(
            self.admitted.manifest(),
            &self.state,
            self.usage,
            &event,
            self.invocation_sequence,
        )
        .map_err(|issues| super::types::validation_error("callback dispatch", &issues))?;
        self.usage = plan.next_usage;
        let Some(invocation) = plan.invocation else {
            return Ok(DispatchResult::Deferred {
                decision: plan.decision,
                usage: self.usage,
            });
        };
        self.invocation_sequence = invocation.sequence;
        self.record_observed_invocation(invocation.callback)?;
        debug_assert_eq!(self.invocation_sequence, invocation.sequence);
        debug_assert_eq!(invocation.generation, self.state.generation);

        match self.executor.invoke(&invocation) {
            Err(executor_error) => self.fail_invocation(InvocationFailureInput {
                invocation: &invocation,
                accounted_bytes: event.accounted_bytes,
                decision: super::CallbackExecutionDecision::ExecutorFailed,
                // The executor reports its own bounded code (wire, value, journal, execution);
                // the generic label would hide which check refused the callback.
                diagnostic: &executor_error,
                outcome: None,
                failure_class: self.executor.failure_class(),
            }),
            Ok(outcome) => self.complete_dispatched_outcome(&invocation, event.accounted_bytes, outcome),
        }
    }

    fn complete_dispatched_outcome(
        &mut self,
        invocation: &super::CallbackInvocation,
        accounted_bytes: u64,
        outcome: super::CallbackOutcome,
    ) -> crate::failures::Result<DispatchResult> {
        let outcome_issues = super::validate_callback_outcome(
            self.admitted.manifest(),
            self.state.generation,
            self.state.incarnation,
            invocation,
            &outcome,
        );
        if !outcome_issues.is_empty() {
            return self.fail_invocation(InvocationFailureInput {
                invocation,
                accounted_bytes,
                decision: super::CallbackExecutionDecision::OutcomeDenied,
                diagnostic: OUTCOME_DENIED_DIAGNOSTIC,
                outcome: Some(&outcome),
                failure_class: super::FailureClass::PolicyViolation,
            });
        }
        let reserved = super::effects::effect_request_count(outcome.effects.len()).and_then(|effect_count| {
            super::reserve_effect_requests(&self.admitted.manifest().resources, self.usage, effect_count)
        });
        let Ok(reserved) = reserved else {
            return self.fail_invocation(InvocationFailureInput {
                invocation,
                accounted_bytes,
                decision: super::CallbackExecutionDecision::OutcomeDenied,
                diagnostic: OUTCOME_DENIED_DIAGNOSTIC,
                outcome: Some(&outcome),
                failure_class: super::FailureClass::ResourceViolation,
            });
        };
        if self.executor.commit_admitted_outcome(invocation, &outcome).is_err() {
            return self.fail_invocation(InvocationFailureInput {
                invocation,
                accounted_bytes,
                decision: super::CallbackExecutionDecision::ExecutorFailed,
                diagnostic: EXECUTOR_ERROR_DIAGNOSTIC,
                outcome: Some(&outcome),
                failure_class: self.executor.failure_class(),
            });
        }
        self.usage = super::effects::effect_request_count(outcome.effects.len())
            .and_then(|effect_count| {
                super::release_callback_resources(reserved, molten_core::system_extension::CallbackResourceRelease {
                    accounted_bytes,
                    effect_count,
                })
            })
            .map_err(|issues| super::types::validation_error("callback resource release", &issues))?;
        if let Some(state_ref) = &outcome.state_ref {
            self.semantic_state_ref = Some(state_ref.clone());
        }
        self.state.health = outcome.health;
        debug_assert!(outcome_issues.is_empty());
        debug_assert_eq!(self.state.health, outcome.health);
        self.finish_executed_outcome(invocation, outcome)
    }

    fn finish_executed_outcome(
        &mut self,
        invocation: &super::CallbackInvocation,
        outcome: super::CallbackOutcome,
    ) -> crate::failures::Result<DispatchResult> {
        let receipt = super::canonical::receipts::callback_receipt(super::canonical::catalog::CallbackReceiptInput {
            manifest_ref: self.admitted.manifest_ref(),
            extension_id: &self.admitted.manifest().extension_id,
            service_id: &self.admitted.manifest().service_id,
            execution_profile: self.admitted.manifest().execution_profile,
            invocation,
            decision: super::CallbackExecutionDecision::Succeeded,
            outcome: Some(&outcome),
            diagnostic: None,
        })?;
        self.record_callback_receipt(receipt.clone())?;
        self.record_current_readiness(&receipt.receipt_ref)?;
        Ok(DispatchResult::Executed {
            approved_effects: receipt.approved_effects.clone(),
            receipt,
            outcome,
        })
    }
}
