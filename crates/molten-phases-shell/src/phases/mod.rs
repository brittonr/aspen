//! Lifecycle facade over `molten_service_fsm_core::phases`.
//!
//! The kernel owns the lifecycle states, actions and transition relation, transition records,
//! receipts and trace events, turn-failure and scope-cleanup receipts, monitor and supervisor
//! receipts, probe and restart governance, service demand admission and the service-state
//! projection, all on canonical packed Preserves. This shell keeps the `IOValue` signatures its
//! callers use and maps kernel denials back to the `Failure` they always were.

#[cfg(test)]
mod tests;

/// Every kernel lifecycle item; the wrappers below shadow the functions whose shell signature
/// takes or returns `IOValue` or the shell `Failure`.
pub use molten_service_fsm_core::phases::*;

type IoValue = preserves::IOValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;
type RuntimeValue = molten_engine_shell::RuntimeValue;

/// The shell failure of a lifecycle kernel denial: the same class and message the shell produced
/// before the extraction.
pub fn lifecycle_failure(error: molten_service_fsm_core::denial::KernelError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::from_kernel(error)
}

fn map_kernel<T>(result: molten_service_fsm_core::denial::Result<T>) -> Result<T> {
    result.map_err(lifecycle_failure)
}

pub fn transition_value(input: &TransitionInput) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(&map_kernel(molten_service_fsm_core::phases::transition_value(input))?)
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
    map_kernel(molten_service_fsm_core::phases::lifecycle_assertion(service_id, kind, target_ref, evidence_refs))
}

// r[impl molten.runtime_spine.service_state_union]
pub fn project_assertions(input: &AssertionInput<'_>) -> Result<AssertionSet> {
    map_kernel(molten_service_fsm_core::phases::project_assertions(input))
}

/// Project a production readiness or service-status state into the shared set.
pub fn project_readiness_state(state: &str) -> Result<AssertionSet> {
    map_kernel(molten_service_fsm_core::phases::project_readiness_state(state))
}
