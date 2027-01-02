use super::*;

impl<E: SystemExtensionExecutor> Dispatcher<E> {
    // r[impl molten.system_extension.typed_effects]
    pub fn route_approved_effects<P: FabricEffectPort>(
        &mut self,
        callback_receipt: &super::CallbackReceipt,
        port: &mut P,
    ) -> crate::failures::Result<Vec<super::EffectCompletion>> {
        let is_receipt_is_host_owned = self.evidence.iter().any(|evidence| {
            matches!(
                evidence,
                Evidence::Callback(receipt) if receipt.receipt_ref == callback_receipt.receipt_ref
            )
        });
        if !is_receipt_is_host_owned || callback_receipt.decision != super::CallbackExecutionDecision::Succeeded {
            return Err(crate::failures::Failure::invalid_harness(
                "system-extension effect routing requires a successful host-owned callback receipt",
            ));
        }
        let effect_issues = super::validate_typed_effects(
            self.admitted.manifest(),
            self.state.generation,
            self.state.incarnation,
            &callback_receipt.approved_effects,
        );
        if !effect_issues.is_empty() {
            return Err(super::types::validation_error("effect routing", &effect_issues));
        }
        debug_assert!(is_receipt_is_host_owned);
        debug_assert!(effect_issues.is_empty());
        self.ensure_evidence_capacity(callback_receipt.approved_effects.len())?;
        self.usage = super::effects::effect_request_count(callback_receipt.approved_effects.len())
            .and_then(|effect_count| {
                super::reserve_effect_requests(&self.admitted.manifest().resources, self.usage, effect_count)
            })
            .map_err(|issues| super::types::validation_error("effect routing resources", &issues))?;

        let routing_result = (|| {
            let mut completions = Vec::with_capacity(callback_receipt.approved_effects.len());
            for effect in &callback_receipt.approved_effects {
                let key = match &effect.target {
                    super::EffectTarget::FabricPort(key) => key,
                    super::EffectTarget::Ambient(ambient) => {
                        return Err(crate::failures::Failure::invalid_harness(format!(
                            "ambient effect reached routing after validation: {}",
                            ambient.as_str()
                        )));
                    }
                };
                let binding = self.admitted.binding_for(key).ok_or_else(|| {
                    crate::failures::Failure::invalid_harness(format!(
                        "system-extension effect port {}@{} is not canonically bound",
                        key.port_id, key.version
                    ))
                })?;
                let output = port.route(binding, effect).map_err(crate::failures::Failure::from)?;
                let completion = super::canonical::receipts::effect_completion(
                    &callback_receipt.receipt_ref,
                    binding,
                    effect,
                    &output,
                )?;
                self.record_evidence(Evidence::EffectCompletion(completion.clone()))?;
                completions.push(completion);
            }
            Ok(completions)
        })();
        self.usage = super::effects::effect_request_count(callback_receipt.approved_effects.len())
            .and_then(|effect_count| super::release_effect_requests(self.usage, effect_count))
            .map_err(|issues| super::types::validation_error("effect routing resource release", &issues))?;
        routing_result
    }

    pub(super) fn record_observed_invocation(&mut self, callback: super::CallbackKind) -> crate::failures::Result<()> {
        let current = self.observations.get(&callback).copied().unwrap_or(0);
        let next = current.checked_add(1).ok_or_else(|| {
            crate::failures::Failure::invalid_harness("system-extension callback observation overflow")
        })?;
        self.observations.insert(callback, next);
        Ok(())
    }

    pub(super) fn record_callback_receipt(&mut self, receipt: super::CallbackReceipt) -> crate::failures::Result<()> {
        self.push_execution_binding_ref(receipt.execution_binding_ref.clone())?;
        self.record_evidence(Evidence::Callback(receipt))
    }

    pub(super) fn record_current_readiness(&mut self, boundary_ref: &str) -> crate::failures::Result<()> {
        let readiness = super::service_readiness(super::ServiceReadinessInput {
            manifest_ref: self.admitted.manifest_ref(),
            extension_id: &self.admitted.manifest().extension_id,
            service_id: &self.admitted.manifest().service_id,
            state: &self.state,
            boundary_ref,
        })?;
        self.record_evidence(Evidence::Readiness(readiness))
    }

    pub fn health(&mut self, logical_tick: u64) -> crate::failures::Result<DispatchResult> {
        self.invoke_lifecycle_callback(super::CallbackKind::Health, None, logical_tick)
    }

    // r[impl molten.system_extension.lifecycle]
    // r[impl molten.system_extension.evidence]
    pub fn checkpoint(&mut self, logical_tick: u64) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_simple_transition(super::LifecycleEventKind::BeginCheckpoint)?;
        let (_, outcome) = self
            .invoke_lifecycle_callback(super::CallbackKind::Checkpoint, None, logical_tick)?
            .require_executed("checkpoint")?;
        let checkpoint_ref = outcome.checkpoint_ref.ok_or_else(|| {
            crate::failures::Failure::invalid_harness("validated checkpoint callback returned no checkpoint ref")
        })?;
        self.apply_transition(super::LifecycleEvent {
            kind: super::LifecycleEventKind::CheckpointSucceeded,
            generation: self.state.generation,
            incarnation: self.state.incarnation,
            next_generation: None,
            checkpoint_ref: Some(checkpoint_ref),
            failure_class: None,
        })
    }

    // r[impl molten.system_extension.lifecycle]
    // r[impl molten.system_extension.evidence]
    pub fn recover(
        &mut self,
        checkpoint_ref: &str,
        logical_tick: u64,
    ) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_simple_transition(super::LifecycleEventKind::BeginRecovery)?;
        self.invoke_lifecycle_callback(super::CallbackKind::Recover, Some(checkpoint_ref), logical_tick)?
            .require_executed("recover")?;
        self.apply_transition(super::LifecycleEvent {
            kind: super::LifecycleEventKind::RecoverySucceeded,
            generation: self.state.generation,
            incarnation: self.state.incarnation,
            next_generation: None,
            checkpoint_ref: Some(checkpoint_ref.to_string()),
            failure_class: None,
        })
    }

    pub fn drain(&mut self, logical_tick: u64) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_simple_transition(super::LifecycleEventKind::BeginDrain)?;
        self.invoke_lifecycle_callback(super::CallbackKind::Drain, None, logical_tick)?
            .require_executed("drain")?;
        self.apply_simple_transition(super::LifecycleEventKind::DrainSucceeded)
    }

    pub fn shutdown(&mut self, logical_tick: u64) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_simple_transition(super::LifecycleEventKind::BeginShutdown)?;
        self.invoke_lifecycle_callback(super::CallbackKind::Shutdown, None, logical_tick)?
            .require_executed("shutdown")?;
        self.apply_simple_transition(super::LifecycleEventKind::ShutdownSucceeded)
    }

    pub fn remove(&mut self) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_simple_transition(super::LifecycleEventKind::Remove)
    }

    // r[impl molten.system_extension.native_host.recovery]
    pub fn observe_host_loss(&mut self) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_transition(super::LifecycleEvent {
            kind: super::LifecycleEventKind::Failure,
            generation: self.state.generation,
            incarnation: self.state.incarnation,
            next_generation: None,
            checkpoint_ref: None,
            failure_class: Some(super::FailureClass::Retryable),
        })
    }

    // r[impl molten.system_extension.supervision]
    pub fn restart(&mut self, logical_tick: u64) -> crate::failures::Result<super::LifecycleReceipt> {
        self.apply_simple_transition(super::LifecycleEventKind::BeginRestart)?;
        if self.admitted.manifest().declares_callback(super::CallbackKind::Recover) {
            let checkpoint_ref = self.state.checkpoint_ref.clone().ok_or_else(|| {
                crate::failures::Failure::invalid_harness("restart recovery requires a canonical checkpoint ref")
            })?;
            return self.recover(&checkpoint_ref, logical_tick);
        }
        self.apply_simple_transition(super::LifecycleEventKind::BeginStart)?;
        self.invoke_lifecycle_callback(super::CallbackKind::Start, None, logical_tick)?
            .require_executed("restart-start")?;
        self.apply_simple_transition(super::LifecycleEventKind::StartSucceeded)
    }

    // r[impl molten.system_extension.lifecycle]
    // r[impl molten.system_extension.evidence]
    pub fn upgrade(
        &mut self,
        next: super::AdmittedManifest,
        next_executor: E,
        checkpoint_ref: &str,
        logical_tick: u64,
    ) -> crate::failures::Result<GenerationReplacementArtifacts> {
        self.replace_generation(super::MigrationOperation::Upgrade, next, next_executor, checkpoint_ref, logical_tick)
    }

    // r[impl molten.system_extension.lifecycle]
    // r[impl molten.system_extension.evidence]
    pub fn rollback(
        &mut self,
        next: super::AdmittedManifest,
        next_executor: E,
        checkpoint_ref: &str,
        logical_tick: u64,
    ) -> crate::failures::Result<GenerationReplacementArtifacts> {
        self.replace_generation(super::MigrationOperation::Rollback, next, next_executor, checkpoint_ref, logical_tick)
    }

    // r[impl molten.system_extension.operator_readback]
    pub fn operator_status(&self) -> crate::failures::Result<super::OperatorStatusRecord> {
        let port_binding_refs = self.admitted.all_binding_refs().map(str::to_string).collect();
        super::canonical::inspect::operator_status(super::OperatorStatus {
            extension_id: self.admitted.manifest().extension_id.clone(),
            service_id: self.admitted.manifest().service_id.clone(),
            manifest_ref: self.admitted.manifest_ref().to_string(),
            generation: self.state.generation.get(),
            phase: self.state.phase,
            execution_profile: self.admitted.manifest().execution_profile,
            port_binding_refs,
            resources: self.admitted.manifest().resources.clone(),
            usage: self.usage,
            health: self.state.health,
            restart_attempts: self.state.restart_attempts,
            checkpoint_ref: self.state.checkpoint_ref.clone(),
            last_lifecycle_ref: self.last_lifecycle_ref.clone(),
            invocation_count: self.invocation_sequence,
        })
    }

    // r[impl molten.system_extension.final_validation]
    pub fn executable_conformance_input(
        &self,
        required_callbacks: Vec<super::CallbackKind>,
    ) -> super::ExecutableConformanceInput {
        let observations = self
            .observations
            .iter()
            .map(|(callback, invocation_count)| super::CallbackObservation {
                callback: *callback,
                invocation_count: *invocation_count,
            })
            .collect();
        super::ExecutableConformanceInput {
            execution_profile: self.admitted.manifest().execution_profile,
            required_callbacks,
            observations,
            execution_binding_refs: self.execution_binding_refs.clone(),
        }
    }
}

/// Counts effect requests for the core reservation ledger, denying a count that `u64` cannot hold.
pub(super) fn effect_request_count(count: usize) -> Result<u64, Vec<super::ResourceIssue>> {
    u64::try_from(count).map_err(|_| vec![super::ResourceIssue::CounterOverflow("effect-requests")])
}
