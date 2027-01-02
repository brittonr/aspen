use crate::adapters::*;

impl SimulatedDurableStateAdapter {
    // r[impl molten.fabric_durability.live_sim_parity]
    pub fn new(
        profile: DurableProfile,
        descriptor: DurableNamespaceDescriptor,
    ) -> molten_node_host::error::Result<Self> {
        if profile.profile.adapter_kind != DurableAdapterKind::DeterministicSimulation {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "simulated durability adapter requires a deterministic-simulation profile",
            ));
        }
        validate_namespace_descriptor(&profile.profile, &descriptor)
            .map_err(|issues| adapter_validation_error("simulated namespace", &issues))?;
        Ok(Self {
            profile,
            state: DurableState::empty(descriptor),
            simulated_ticks: 0,
        })
    }

    pub fn state(&self) -> &DurableState {
        &self.state
    }

    pub const fn simulated_ticks(&self) -> u64 {
        self.simulated_ticks
    }

    pub fn append(
        &mut self,
        request: &AppendRequest,
        fault: Option<&SimulatedFault>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        if matches!(fault, Some(SimulatedFault::CrashBeforeMutation | SimulatedFault::CapacityExhausted)) {
            let operation = if matches!(fault, Some(SimulatedFault::CapacityExhausted)) {
                "simulated-capacity-exhausted-before-append"
            } else {
                "simulated-crash-before-append"
            };
            return self.synthetic_transition(MutationOutcome::FailedBeforeMutation, operation);
        }
        let mut transition = append_log(&self.profile.profile, &self.state, request)
            .map_err(|issues| adapter_validation_error("simulated append", &issues))?;
        if matches!(fault, Some(SimulatedFault::ResponseLostAfterCommit)) {
            transition.outcome = MutationOutcome::Uncertain;
            transition.operation = "simulated-response-loss-after-append".to_string();
            transition.retry_safe = false;
            transition.reconciliation_required = true;
        }
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn flush(
        &mut self,
        generation: u64,
        durability: DurabilityLevel,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition = flush_log(&self.profile.profile, &self.state, generation, durability)
            .map_err(|issues| adapter_validation_error("simulated flush", &issues))?;
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn apply_batch(
        &mut self,
        request: &AtomicBatchRequest,
        fault: Option<&SimulatedFault>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        if matches!(fault, Some(SimulatedFault::CrashBeforeMutation | SimulatedFault::CapacityExhausted)) {
            let operation = if matches!(fault, Some(SimulatedFault::CapacityExhausted)) {
                "simulated-capacity-exhausted-before-batch"
            } else {
                "simulated-crash-before-batch"
            };
            return self.synthetic_transition(MutationOutcome::FailedBeforeMutation, operation);
        }
        let mut transition = apply_atomic_batch(&self.profile.profile, &self.state, request)
            .map_err(|issues| adapter_validation_error("simulated batch", &issues))?;
        if matches!(fault, Some(SimulatedFault::ResponseLostAfterCommit)) {
            transition.outcome = MutationOutcome::Uncertain;
            transition.operation = "simulated-response-loss-after-batch".to_string();
            transition.retry_safe = false;
            transition.reconciliation_required = true;
        }
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn truncate(
        &mut self,
        generation: u64,
        retain_from_sequence: u64,
        authority_ref: Option<&str>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition =
            truncate_log(&self.profile.profile, &self.state, molten_core::fabric_durability::LogTruncationInput {
                generation,
                retain_from_sequence,
                authority_ref,
            })
            .map_err(|issues| adapter_validation_error("simulated truncate", &issues))?;
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn create_snapshot(
        &mut self,
        request: &SnapshotRequest,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition = create_snapshot(&self.profile.profile, &self.state, request)
            .map_err(|issues| adapter_validation_error("simulated snapshot", &issues))?;
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    // r[impl molten.fabric_durability.snapshot_compaction]
    pub fn retire_superseded_snapshots(
        &mut self,
        generation: u64,
        keep_snapshot_ref: &str,
        authority_ref: Option<&str>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition = retire_superseded_snapshots(
            &self.profile.profile,
            &self.state,
            generation,
            keep_snapshot_ref,
            authority_ref,
        )
        .map_err(|issues| adapter_validation_error("simulated snapshot retirement", &issues))?;
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    // r[impl molten.fabric_durability.snapshot_compaction]
    pub fn truncate_snapshot_covered(
        &mut self,
        generation: u64,
        snapshot_ref: &str,
        retain_from_sequence: u64,
        authority_ref: Option<&str>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition = truncate_snapshot_covered(
            &self.profile.profile,
            &self.state,
            &molten_core::fabric_durability::CoveredTruncationInput {
                generation,
                snapshot_ref,
                retain_from_sequence,
                authority_ref,
            },
        )
        .map_err(|issues| adapter_validation_error("simulated covered truncation", &issues))?;
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn apply_effect(
        &mut self,
        command: &EffectTransactionCommand,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition = apply_effect_transaction(&self.profile.profile, &self.state, command)
            .map_err(|issues| adapter_validation_error("simulated effect", &issues))?;
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn inject_fault(&mut self, fault: &SimulatedFault) -> molten_node_host::error::Result<TransitionEnvelope> {
        let transition = match fault {
            SimulatedFault::DelayCompletion { ticks } => {
                self.simulated_ticks = self.simulated_ticks.checked_add(*ticks).ok_or_else(|| {
                    molten_node_host::error::Failure::invalid_harness("simulated durability time overflow")
                })?;
                DurableTransition {
                    next: self.state.clone(),
                    outcome: MutationOutcome::Validated,
                    operation: "simulated-latency".to_string(),
                    affected_items: 0,
                    affected_bytes: 0,
                    retry_safe: true,
                    reconciliation_required: false,
                }
            }
            SimulatedFault::ProcessCrash => simulate_process_crash(&self.state),
            SimulatedFault::CorruptSnapshot { snapshot_ref } => {
                let next = mark_snapshot_corrupt(&self.state, snapshot_ref)
                    .map_err(|issue| adapter_validation_error("corrupt snapshot", &[issue]))?;
                DurableTransition {
                    next,
                    outcome: MutationOutcome::FailedAfterPossibleMutation,
                    operation: "simulated-snapshot-corruption".to_string(),
                    affected_items: 1,
                    affected_bytes: 0,
                    retry_safe: false,
                    reconciliation_required: true,
                }
            }
            SimulatedFault::CrashBeforeMutation
            | SimulatedFault::ResponseLostAfterCommit
            | SimulatedFault::CapacityExhausted => {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "operation-scoped durability fault requires append or batch execution",
                ));
            }
        };
        let canonical = durable_transition(&self.profile, &transition)?;
        self.state = transition.next;
        Ok(canonical)
    }

    pub fn recovery(&self, inventory: &RecoveryInventory) -> molten_node_host::error::Result<RecoveryEnvelope> {
        recovery_decision(&self.profile, &self.state, evaluate_recovery(&self.state, inventory))
    }

    fn synthetic_transition(
        &self,
        outcome: MutationOutcome,
        operation: &str,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        durable_transition(&self.profile, &DurableTransition {
            next: self.state.clone(),
            outcome,
            operation: operation.to_string(),
            affected_items: 0,
            affected_bytes: 0,
            retry_safe: true,
            reconciliation_required: false,
        })
    }
}

pub(in crate::adapters) fn initialize_tables(database: &redb::Database) -> molten_node_host::error::Result<()> {
    let write = database.begin_write().map_err(adapter_error)?;
    {
        write.open_table(LOG_TABLE).map_err(adapter_error)?;
        write.open_table(ORDERED_TABLE).map_err(adapter_error)?;
        write.open_table(SNAPSHOT_TABLE).map_err(adapter_error)?;
        write.open_table(EFFECT_TABLE).map_err(adapter_error)?;
        write.open_table(HARD_STATE_TABLE).map_err(adapter_error)?;
    }
    write.commit().map_err(adapter_error)
}
