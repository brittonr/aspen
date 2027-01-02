//! Applying one coordination request: duplicate replay, admission, reads, and the commit or denial
//! of a primitive transition.

// Each step is named so its items do not repeat the module name.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod finalize;
mod observe;
pub mod proposal;
mod refusal;

use crate::chronology::CoordinationClockPort;
use crate::roster::CommandScreen;

// r[impl molten.coordination.no_std_coordination_and_registry_kernel]
/// Applies one canonical coordination request. A replayed operation id returns its prior receipt; a
/// request that fails admission, or whose transition is refused, is denied with the state
/// preserved; a passing mutation samples the clock port once, commits through the control registry,
/// and only then reflects its status assertion. `screen` classifies commands the control registry
/// cannot parse.
pub fn apply_control_request<C: CoordinationClockPort>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request_value: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> Result<crate::machine::ControlApplyResult, crate::machine::RuntimeError<C::Error>> {
    let request = crate::petition::parse_control_request(request_value)?;
    let current_snapshot = crate::capture::snapshot_from_state(&runtime.state)?;
    if let Some(existing) = runtime.applied_operations.get(&request.operation_id_ref).cloned() {
        return Ok(refusal::replay_or_conflicting_duplicate(runtime, request, current_snapshot, existing)?);
    }
    let mut diagnostics = Vec::new();
    crate::gatekeeping::collect_admission_diagnostics(&runtime.manifest, &runtime.raft, &request, &mut diagnostics)?;
    if !diagnostics.is_empty() {
        return Ok(refusal::deny_result(runtime, request, current_snapshot, diagnostics, &["admission-gate", "fail"])?);
    }
    if request.operation == crate::vocab::OP_READ {
        return Ok(observe::apply_control_read(runtime, request)?);
    }
    // A clock-port failure is an infrastructure error, not a decision: it returns the port's error
    // before any receipt or operation is recorded, so a retry with the same operation id samples
    // again.
    let sample = runtime.sample_clock().map_err(crate::machine::RuntimeError::Clock)?;
    let committed = crate::mechanics::Committed {
        state: &runtime.state,
        manifest: &runtime.manifest,
    };
    let transition = crate::mechanics::primitive_transition(committed, &request, &sample)?;
    debug_assert!(diagnostics.is_empty());
    debug_assert_ne!(request.operation, crate::vocab::OP_READ);
    if transition.decision == "pass" {
        return Ok(finalize::commit_prepared_mutation(runtime, request, current_snapshot, transition, screen)?);
    }
    let extra_check = &["semantic-state-transition", "fail"];
    Ok(refusal::deny_transition_result(runtime, request, current_snapshot, transition, extra_check)?)
}

pub(crate) struct EvidenceValuesInput<'a> {
    pub(crate) request: &'a crate::petition::ControlRequest,
    pub(crate) receipt: &'a crate::voucher::ControlReceipt,
    pub(crate) token: Option<&'a crate::tokens::FencingToken>,
    pub(crate) snapshot: &'a crate::capture::ControlStateSnapshot,
    pub(crate) assertions: &'a [crate::projection::ControlStatusAssertion],
    pub(crate) read: Option<&'a crate::roster::RaftReadReceipt>,
}

/// Request, snapshot, receipt, token, read receipt (with its engine-normalized form), and
/// assertions.
pub(crate) fn evidence_values_for(input: EvidenceValuesInput<'_>) -> Vec<molten_preserves_core::model::PackedValue> {
    let mut values = vec![
        input.request.value.clone(),
        input.snapshot.value.clone(),
        input.receipt.value.clone(),
    ];
    if let Some(token) = input.token {
        values.push(token.value.clone());
    }
    if let Some(read) = input.read {
        values.push(read.value.clone());
        let epoch = crate::roster::INITIAL_CONSENSUS_ENGINE_EPOCH;
        if let Ok(normalized) = crate::roster::normalized_raft_read_receipt_value(read, epoch) {
            values.push(normalized);
        }
    }
    values.extend(input.assertions.iter().map(|assertion| assertion.value.clone()));
    values
}
