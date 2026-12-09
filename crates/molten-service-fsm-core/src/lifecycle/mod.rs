//! Lifecycle states, actions and the transition relation; transition records, receipts and trace
//! events; turn-failure rollback and scope-cleanup receipts over the dataspace kernel; monitor
//! receipts and supervisor decisions; probe and restart governance; service demand admission; and
//! the service-state assertion projection.
//!
//! Every record is built on canonical packed Preserves, so its bytes and `blake3:` identity are
//! the ones the `molten` shell produced before the extraction. Text rendering stays in the shell.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod governance;
mod graph;
mod outcomes;
mod records;
mod shared;
mod transitions;
mod values;
mod verify;
mod vocabulary;

#[cfg(test)]
mod tests;

pub use governance::budget::RestartDecision;
pub use governance::budget::RestartDecisionInput;
pub use governance::budget::evaluate_restart_decision;
pub use governance::health::BackoffProfile;
pub use governance::health::LifecycleProbe;
pub use governance::health::ProbeKind;
pub use governance::health::backoff_profile_to_value;
pub use governance::health::detect_flapping_probes;
pub use governance::health::evaluate_readiness;
pub use governance::health::probe_to_value;
pub use governance::health::validate_probe_results;
pub use graph::ActionTarget;
pub use graph::LIFECYCLE_ACTION_COUNT;
pub use graph::LIFECYCLE_ACTION_TARGET_COUNT;
pub use graph::LIFECYCLE_ACTION_TARGETS;
pub use graph::LIFECYCLE_ACTIONS;
pub use graph::LIFECYCLE_STATE_COUNT;
pub use graph::LIFECYCLE_STATES;
pub use graph::LIFECYCLE_TRANSITION_COUNT;
pub use graph::LIFECYCLE_TRANSITIONS;
pub use graph::StateTransition;
pub use graph::action_matches_target;
pub use graph::action_target_relation;
pub use graph::allowed_transition;
pub use graph::allowed_transition_relation;
pub use graph::lifecycle_actions;
pub use graph::lifecycle_state_reachable;
pub use graph::lifecycle_states;
pub use graph::lifecycle_successor_states;
pub use graph::reachable_lifecycle_states;
pub use outcomes::rollback::scope_cleanup_receipt;
pub use outcomes::rollback::turn_failure_receipt;
pub use outcomes::supervision::monitor_receipt;
pub use outcomes::supervision::supervisor_decision_receipt;
pub use records::MonitorInput;
pub use records::MonitorReceipt;
pub use records::RestartWindow;
pub use records::ScopeCleanupInput;
pub use records::ScopeCleanupReceipt;
pub use records::SupervisorDecisionInput;
pub use records::SupervisorDecisionReceipt;
pub use records::SupervisorPolicy;
pub use records::TraceEvent;
pub use records::TransitionInput;
pub use records::TransitionReceipt;
pub use records::TransitionReceiptValidation;
pub use records::TransitionRecord;
pub use records::TurnFailureInput;
pub use records::TurnFailureReceipt;
pub use shared::admission::ServiceDemandEvaluation;
pub use shared::admission::ServiceDemandEvaluationInput;
pub use shared::admission::ServiceDependencyInput;
pub use shared::admission::evaluate_service_demand;
pub use shared::admission::service_lifecycle_assertion;
pub use shared::table::ServiceStateMappingRow;
pub use shared::table::ServiceStateVocabulary;
pub use shared::table::service_state_mapping;
pub use shared::union::ServiceAssertionInput;
pub use shared::union::ServiceAssertionSet;
pub use shared::union::ServiceReadinessOutcome;
pub use shared::union::ServiceRequirement;
pub use shared::union::ServiceStateAssertion;
pub use shared::union::project_readiness_state;
pub use shared::union::project_service_assertions;
pub use transitions::trace_event;
pub use transitions::transition_diagnostics;
pub use transitions::transition_receipt;
pub use transitions::transition_record;
pub use transitions::transition_value;
pub use verify::validate_transition_receipt;
pub use vocabulary::Action;
pub use vocabulary::EntityKind;
pub use vocabulary::RestartStrategy;
pub use vocabulary::ServiceAssertionKind;
pub use vocabulary::State;
pub use vocabulary::TurnFailureKind;
