use super::*;

impl<E: SystemExtensionExecutor> Dispatcher<E> {
    fn validate_replacement(
        &self,
        next: &super::AdmittedManifest,
        next_executor: &E,
        checkpoint_ref: &str,
    ) -> crate::failures::Result<(String, String)> {
        self.ensure_evidence_capacity(REPLACEMENT_EVIDENCE_ITEMS)?;
        if self.admitted.manifest().extension_id != next.manifest().extension_id
            || self.admitted.manifest().service_id != next.manifest().service_id
        {
            return Err(crate::failures::Failure::invalid_harness(
                "system-extension generation replacement changed extension or service identity",
            ));
        }
        if next_executor.execution_profile() != next.manifest().execution_profile {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension replacement profile mismatch: executor={} manifest={}",
                next_executor.execution_profile().as_str(),
                next.manifest().execution_profile.as_str()
            )));
        }
        if !next.manifest().declares_callback(super::CallbackKind::Recover)
            || self.state.checkpoint_ref.as_deref() != Some(checkpoint_ref)
        {
            let msg = if !next.manifest().declares_callback(super::CallbackKind::Recover) {
                "system-extension replacement manifest must declare recover callback"
            } else {
                "system-extension replacement checkpoint does not match active state"
            };
            return Err(crate::failures::Failure::invalid_harness(msg));
        }
        let source_schema = self.admitted.manifest().state_schema.clone();
        let target_schema = next.manifest().state_schema.clone();
        super::plan_state_migration(next.manifest(), molten_core::system_extension::MigrationSchemaPair {
            source_schema: &source_schema,
            target_schema: &target_schema,
        })
        .map_err(|issues| super::types::validation_error("state migration", &issues))?;
        Ok((source_schema, target_schema))
    }

    pub(super) fn replace_generation(
        &mut self,
        operation: super::MigrationOperation,
        next: super::AdmittedManifest,
        next_executor: E,
        checkpoint_ref: &str,
        logical_tick: u64,
    ) -> crate::failures::Result<GenerationReplacementArtifacts> {
        let (source_schema, target_schema) = self.validate_replacement(&next, &next_executor, checkpoint_ref)?;
        let previous_manifest_ref = self.admitted.manifest_ref().to_string();
        let next_manifest_ref = next.manifest_ref().to_string();
        let next_generation = self
            .state
            .generation
            .checked_add(GENERATION_INCREMENT)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("system-extension generation overflow"))?;
        let (begin_kind, completion_kind) = match operation {
            super::MigrationOperation::Upgrade => {
                (super::LifecycleEventKind::BeginUpgrade, super::LifecycleEventKind::UpgradeSucceeded)
            }
            super::MigrationOperation::Rollback => {
                (super::LifecycleEventKind::BeginRollback, super::LifecycleEventKind::RollbackSucceeded)
            }
        };
        let begin = self.apply_transition(super::LifecycleEvent {
            kind: begin_kind,
            generation: self.state.generation,
            incarnation: self.state.incarnation,
            next_generation: Some(next_generation),
            checkpoint_ref: None,
            failure_class: None,
        })?;
        let migration = super::canonical::receipts::state_migration_record(
            super::canonical::receipts::StateMigrationReceiptInput {
                operation,
                extension_id: &next.manifest().extension_id,
                service_id: &next.manifest().service_id,
                previous_manifest_ref: &previous_manifest_ref,
                next_manifest_ref: &next_manifest_ref,
                source_schema: &source_schema,
                target_schema: &target_schema,
                checkpoint_ref,
                generation: next_generation.get(),
            },
        )?;
        self.record_evidence(Evidence::Migration(migration.clone()))?;
        self.admitted = next;
        self.executor = next_executor;
        let (callback, _outcome) = self
            .invoke_lifecycle_callback(super::CallbackKind::Recover, Some(checkpoint_ref), logical_tick)?
            .require_executed("generation replacement recovery")?;
        let completion = self.apply_simple_transition(completion_kind)?;
        Ok(GenerationReplacementArtifacts {
            begin,
            migration,
            callback,
            completion,
            status: self.operator_status()?,
        })
    }

    pub(super) fn invoke_lifecycle_callback(
        &mut self,
        callback: super::CallbackKind,
        payload_ref: Option<&str>,
        logical_tick: u64,
    ) -> crate::failures::Result<DispatchResult> {
        let budget = DispatchBudget {
            accounted_bytes: LIFECYCLE_CALLBACK_BYTES,
            logical_tick,
        };
        let event = self.build_event(callback, payload_ref, budget)?;
        self.dispatch(event)
    }

    pub(super) fn build_event(
        &mut self,
        callback: super::CallbackKind,
        payload_ref: Option<&str>,
        budget: DispatchBudget,
    ) -> crate::failures::Result<super::CallbackEvent> {
        let event_sequence = self
            .event_sequence
            .checked_add(1)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("system-extension event sequence overflow"))?;
        let deadline_tick = budget
            .logical_tick
            .checked_add(self.admitted.manifest().resources.callback_deadline_ticks)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("system-extension callback deadline overflow"))?;
        let value = super::canonical::events::callback_event_value(super::canonical::events::CallbackEventInput {
            callback,
            generation: self.state.generation.get(),
            sequence: event_sequence,
            payload_ref,
            logical_tick: budget.logical_tick,
            deadline_tick,
        });
        let event_ref = crate::codec::canonical_hash(&value)?;
        self.event_sequence = event_sequence;
        Ok(super::CallbackEvent {
            callback,
            generation: self.state.generation,
            incarnation: self.state.incarnation,
            event_ref,
            payload_ref: payload_ref.map(str::to_string),
            accounted_bytes: budget.accounted_bytes,
            logical_tick: budget.logical_tick,
            deadline_tick: Some(deadline_tick),
            cancellation_requested: false,
        })
    }

    pub(super) fn fail_invocation(
        &mut self,
        input: InvocationFailureInput<'_>,
    ) -> crate::failures::Result<DispatchResult> {
        let InvocationFailureInput {
            invocation,
            accounted_bytes,
            decision,
            diagnostic,
            outcome,
            failure_class,
        } = input;
        self.usage =
            super::release_callback_resources(self.usage, molten_core::system_extension::CallbackResourceRelease {
                accounted_bytes,
                effect_count: 0,
            })
            .map_err(|issues| super::types::validation_error("failed callback resource release", &issues))?;
        let receipt = super::canonical::receipts::callback_receipt(super::canonical::catalog::CallbackReceiptInput {
            manifest_ref: self.admitted.manifest_ref(),
            extension_id: &self.admitted.manifest().extension_id,
            service_id: &self.admitted.manifest().service_id,
            execution_profile: self.admitted.manifest().execution_profile,
            invocation,
            decision,
            outcome,
            diagnostic: Some(diagnostic),
        })?;
        self.record_callback_receipt(receipt.clone())?;
        let lifecycle = self.apply_transition(super::LifecycleEvent {
            kind: super::LifecycleEventKind::Failure,
            generation: self.state.generation,
            incarnation: self.state.incarnation,
            next_generation: None,
            checkpoint_ref: None,
            failure_class: Some(failure_class),
        })?;
        Ok(DispatchResult::Failed { receipt, lifecycle })
    }

    pub(super) fn apply_simple_transition(
        &mut self,
        kind: super::LifecycleEventKind,
    ) -> crate::failures::Result<super::LifecycleReceipt> {
        let generation = if kind == super::LifecycleEventKind::Install {
            self.admitted.manifest().initial_generation
        } else {
            self.state.generation
        };
        self.apply_transition(super::LifecycleEvent::simple(kind, generation, self.state.incarnation))
    }

    pub(super) fn apply_transition(
        &mut self,
        event: super::LifecycleEvent,
    ) -> crate::failures::Result<super::LifecycleReceipt> {
        self.ensure_evidence_capacity(TRANSITION_EVIDENCE_ITEMS)?;
        let previous = self.state.clone();
        let next = super::plan_lifecycle_transition(
            &previous,
            &event,
            self.usage,
            self.admitted.manifest().resources.max_restart_attempts,
        )
        .map_err(|issues| super::types::validation_error("lifecycle transition", &issues))?;
        let receipt = super::canonical::catalog::lifecycle_receipt(super::canonical::catalog::LifecycleReceiptInput {
            manifest_ref: self.admitted.manifest_ref(),
            extension_id: &self.admitted.manifest().extension_id,
            service_id: &self.admitted.manifest().service_id,
            previous: &previous,
            next: &next,
            event: &event,
            usage: self.usage,
        })?;
        self.state = next;
        self.last_lifecycle_ref = Some(receipt.receipt_ref.clone());
        self.record_evidence(Evidence::Lifecycle(receipt.clone()))?;
        self.record_current_readiness(&receipt.receipt_ref)?;
        Ok(receipt)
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

    pub(super) fn push_execution_binding_ref(&mut self, execution_binding_ref: String) -> crate::failures::Result<()> {
        if self.execution_binding_refs.len() >= MAX_HOST_EVIDENCE_ITEMS {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension execution binding count exceeds {MAX_HOST_EVIDENCE_ITEMS}"
            )));
        }
        self.execution_binding_refs.push(execution_binding_ref);
        Ok(())
    }

    pub(super) fn ensure_evidence_capacity(&self, additional: usize) -> crate::failures::Result<()> {
        let total = self
            .evidence
            .len()
            .checked_add(additional)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("system-extension evidence count overflow"))?;
        if total > MAX_HOST_EVIDENCE_ITEMS {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension evidence count {total} exceeds {MAX_HOST_EVIDENCE_ITEMS}"
            )));
        }
        Ok(())
    }

    pub(super) fn record_evidence(&mut self, evidence: Evidence) -> crate::failures::Result<()> {
        if self.evidence.len() >= MAX_HOST_EVIDENCE_ITEMS {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension evidence count exceeds {MAX_HOST_EVIDENCE_ITEMS}"
            )));
        }
        self.evidence.push(evidence);
        Ok(())
    }
}
