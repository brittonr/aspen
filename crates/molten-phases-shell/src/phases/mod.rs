//! Lifecycle facade over `molten_service_fsm_core::phases`.
//!
//! The kernel owns the lifecycle states, actions and transition relation, transition records,
//! receipts and trace events, turn-failure and scope-cleanup receipts, monitor and supervisor
//! receipts, probe and restart governance, service demand admission and the service-state
//! projection, all on canonical packed Preserves. This shell keeps the `IOValue` signatures its
//! callers use and maps kernel denials back to the `Failure` they always were.

#[cfg(test)]
mod tests;

mod core_types {
    mod graph_terms {
        pub use molten_service_fsm_core::phases::ActionTarget;
        pub use molten_service_fsm_core::phases::LIFECYCLE_ACTION_COUNT;
        pub use molten_service_fsm_core::phases::LIFECYCLE_ACTION_TARGET_COUNT;
        pub use molten_service_fsm_core::phases::LIFECYCLE_ACTION_TARGETS;
        pub use molten_service_fsm_core::phases::LIFECYCLE_ACTIONS;
        pub use molten_service_fsm_core::phases::LIFECYCLE_STATE_COUNT;
        pub use molten_service_fsm_core::phases::LIFECYCLE_STATES;
        pub use molten_service_fsm_core::phases::LIFECYCLE_TRANSITION_COUNT;
        pub use molten_service_fsm_core::phases::LIFECYCLE_TRANSITIONS;
        pub use molten_service_fsm_core::phases::StateTransition;
    }

    mod graph_queries {
        pub use molten_service_fsm_core::phases::action_matches_target;
        pub use molten_service_fsm_core::phases::action_target_relation;
        pub use molten_service_fsm_core::phases::allowed_transition;
        pub use molten_service_fsm_core::phases::allowed_transition_relation;
        pub use molten_service_fsm_core::phases::lifecycle_actions;
        pub use molten_service_fsm_core::phases::lifecycle_state_reachable;
        pub use molten_service_fsm_core::phases::lifecycle_states;
        pub use molten_service_fsm_core::phases::lifecycle_successor_states;
        pub use molten_service_fsm_core::phases::reachable_lifecycle_states;
        pub use molten_service_fsm_core::phases::transition_diagnostics;
    }

    mod vocab {
        pub use molten_service_fsm_core::phases::Action;
        pub use molten_service_fsm_core::phases::AssertionKind;
        pub use molten_service_fsm_core::phases::BackoffProfile;
        pub use molten_service_fsm_core::phases::EntityKind;
        pub use molten_service_fsm_core::phases::LifecycleProbe;
        pub use molten_service_fsm_core::phases::ProbeKind;
        pub use molten_service_fsm_core::phases::RestartDecision;
        pub use molten_service_fsm_core::phases::RestartDecisionInput;
        pub use molten_service_fsm_core::phases::RestartStrategy;
        pub use molten_service_fsm_core::phases::State;
        pub use molten_service_fsm_core::phases::TurnFailureKind;
    }

    mod data_part1 {
        pub use molten_service_fsm_core::phases::MonitorInput;
        pub use molten_service_fsm_core::phases::MonitorReceipt;
        pub use molten_service_fsm_core::phases::RestartWindow;
        pub use molten_service_fsm_core::phases::ScopeCleanupInput;
        pub use molten_service_fsm_core::phases::ScopeCleanupReceipt;
        pub use molten_service_fsm_core::phases::SupervisorDecisionInput;
        pub use molten_service_fsm_core::phases::SupervisorDecisionReceipt;
        pub use molten_service_fsm_core::phases::SupervisorPolicy;
        pub use molten_service_fsm_core::phases::TraceEvent;
        pub use molten_service_fsm_core::phases::TransitionInput;
        pub use molten_service_fsm_core::phases::TransitionReceipt;
        pub use molten_service_fsm_core::phases::TransitionReceiptValidation;
    }

    mod data_part2 {
        pub use molten_service_fsm_core::phases::AssertionInput;
        pub use molten_service_fsm_core::phases::AssertionSet;
        pub use molten_service_fsm_core::phases::DemandEvaluation;
        pub use molten_service_fsm_core::phases::DemandEvaluationInput;
        pub use molten_service_fsm_core::phases::DependencyInput;
        pub use molten_service_fsm_core::phases::LifecycleRequirement;
        pub use molten_service_fsm_core::phases::ReadinessOutcome;
        pub use molten_service_fsm_core::phases::StateAssertion;
        pub use molten_service_fsm_core::phases::StateMappingRow;
        pub use molten_service_fsm_core::phases::StateVocabulary;
        pub use molten_service_fsm_core::phases::TransitionRecord;
        pub use molten_service_fsm_core::phases::TurnFailureInput;
    }

    mod data_part3 {
        pub use molten_service_fsm_core::phases::TurnFailureReceipt;
        pub use molten_service_fsm_core::phases::backoff_profile_to_value;
        pub use molten_service_fsm_core::phases::probe_to_value;
        pub use molten_service_fsm_core::phases::state_mapping;
    }

    pub use self::data_part1::*;
    pub use self::data_part2::*;
    pub use self::data_part3::*;
    pub use self::graph_queries::*;
    pub use self::graph_terms::*;
    pub use self::vocab::*;
}

mod wrappers {
    mod step_ops {
        use super::super::*;

        /// The shell failure of a lifecycle kernel denial: the same class and message the shell
        /// produced before the extraction.
        pub fn lifecycle_failure(
            error: molten_service_fsm_core::denial::KernelError,
        ) -> molten_node_host::error::Failure {
            molten_node_host::error::Failure::from_kernel(error)
        }

        pub fn transition_value(input: &TransitionInput) -> Result<IoValue> {
            molten_preserves_shell::iovalue_from_packed(&map_kernel(
                molten_service_fsm_core::phases::transition_value(input),
            )?)
        }

        pub fn transition_record(input: &TransitionInput) -> Result<TransitionRecord> {
            map_kernel(molten_service_fsm_core::phases::transition_record(input))
        }

        pub fn transition_receipt(input: &TransitionInput) -> Result<TransitionReceipt> {
            map_kernel(molten_service_fsm_core::phases::transition_receipt(input))
        }

        pub fn trace_event(input: &TransitionInput) -> Result<TraceEvent> {
            map_kernel(molten_service_fsm_core::phases::trace_event(input))
        }

        /// Validates an `IOValue` transition receipt against its `IOValue` transition record.
        pub fn validate_transition_receipt(
            transition_value: &IoValue,
            receipt_value: &IoValue,
            expected_receipt_ref: Option<&str>,
        ) -> Result<TransitionReceiptValidation> {
            let transition_value = molten_preserves_shell::packed_from_iovalue(transition_value)?;
            let receipt_value = molten_preserves_shell::packed_from_iovalue(receipt_value)?;
            map_kernel(molten_service_fsm_core::phases::validate_transition_receipt(
                &transition_value,
                &receipt_value,
                expected_receipt_ref,
            ))
        }

        pub fn turn_failure_receipt(input: &TurnFailureInput<'_>) -> Result<TurnFailureReceipt> {
            map_kernel(molten_service_fsm_core::phases::turn_failure_receipt(input))
        }

        pub fn scope_cleanup_receipt(input: &ScopeCleanupInput<'_>) -> Result<ScopeCleanupReceipt> {
            map_kernel(molten_service_fsm_core::phases::scope_cleanup_receipt(input))
        }

        pub fn monitor_receipt(input: &MonitorInput<'_>) -> Result<MonitorReceipt> {
            map_kernel(molten_service_fsm_core::phases::monitor_receipt(input))
        }

        pub fn supervisor_decision_receipt(input: &SupervisorDecisionInput<'_>) -> Result<SupervisorDecisionReceipt> {
            map_kernel(molten_service_fsm_core::phases::supervisor_decision_receipt(input))
        }
    }

    mod health_ops {
        use super::super::*;

        pub fn validate_probe_results(probes: &[LifecycleProbe], current_generation: u64) -> Result<Vec<String>> {
            map_kernel(molten_service_fsm_core::phases::validate_probe_results(probes, current_generation))
        }

        pub fn detect_flapping_probes(probes: &[LifecycleProbe], threshold: u64) -> Result<Vec<String>> {
            map_kernel(molten_service_fsm_core::phases::detect_flapping_probes(probes, threshold))
        }

        pub fn evaluate_restart_decision(input: &RestartDecisionInput) -> Result<RestartDecision> {
            map_kernel(molten_service_fsm_core::phases::evaluate_restart_decision(input))
        }

        pub fn evaluate_readiness(probe: &LifecycleProbe, current_generation: u64) -> Result<String> {
            map_kernel(molten_service_fsm_core::phases::evaluate_readiness(probe, current_generation))
        }

        pub fn evaluate_demand(input: &DemandEvaluationInput<'_>) -> Result<DemandEvaluation> {
            map_kernel(molten_service_fsm_core::phases::evaluate_demand(input))
        }

        pub fn lifecycle_assertion(
            service_id: &str,
            kind: AssertionKind,
            target_ref: Option<&str>,
            evidence_refs: &[String],
        ) -> Result<RuntimeValue> {
            map_kernel(molten_service_fsm_core::phases::lifecycle_assertion(
                service_id,
                kind,
                target_ref,
                evidence_refs,
            ))
        }

        // r[impl molten.runtime_spine.service_state_union]
        pub fn project_assertions(input: &AssertionInput<'_>) -> Result<AssertionSet> {
            map_kernel(molten_service_fsm_core::phases::project_assertions(input))
        }

        /// Project a production readiness or service-status state into the shared set.
        pub fn project_readiness_state(state: &str) -> Result<AssertionSet> {
            map_kernel(molten_service_fsm_core::phases::project_readiness_state(state))
        }
    }

    pub use self::health_ops::*;
    pub use self::step_ops::*;
}

pub use self::core_types::*;
pub use self::wrappers::*;

type IoValue = preserves::IOValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;
type RuntimeValue = molten_engine_shell::RuntimeValue;

fn map_kernel<T>(result: molten_service_fsm_core::denial::Result<T>) -> Result<T> {
    result.map_err(lifecycle_failure)
}
