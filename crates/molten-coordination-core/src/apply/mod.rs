//! Applying one coordination request: duplicate replay, admission, reads, and the commit or denial
//! of a primitive transition.

// Each step is named so its items do not repeat the module name; `intent` keeps its public path.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod finalize;
mod observe;
#[doc(hidden)]
pub mod proposal;
mod refusal;

compat_module!(intent, proposal);

use crate::registry::CommandScreen;
use crate::time::CoordinationClockPort;

// r[impl molten.coordination.no_std_coordination_and_registry_kernel]
/// Applies one canonical coordination request. A replayed operation id returns its prior receipt; a
/// request that fails admission, or whose transition is refused, is denied with the state
/// preserved; a passing mutation samples the clock port once, commits through the control registry,
/// and only then reflects its status assertion. `screen` classifies commands the control registry
/// cannot parse.
pub fn apply_coordination_request<C: CoordinationClockPort>(
    runtime: &mut crate::runtime::CoordinationRuntime<C>,
    request_value: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> Result<crate::runtime::CoordinationApplyResult, crate::runtime::RuntimeError<C::Error>> {
    let request = crate::request::parse_coordination_request(request_value)?;
    let current_snapshot = crate::snapshot::snapshot_from_state(&runtime.state)?;
    if let Some(existing) = runtime.applied_operations.get(&request.operation_id_ref).cloned() {
        return Ok(refusal::replay_or_conflicting_duplicate(runtime, request, current_snapshot, existing)?);
    }
    let mut diagnostics = Vec::new();
    crate::status::collect_admission_diagnostics(&runtime.manifest, &runtime.raft, &request, &mut diagnostics)?;
    if !diagnostics.is_empty() {
        return Ok(refusal::deny_result(runtime, request, current_snapshot, diagnostics, &["admission-gate", "fail"])?);
    }
    if request.operation == crate::vocab::OP_READ {
        return Ok(observe::apply_coordination_read(runtime, request)?);
    }
    // A clock-port failure is an infrastructure error, not a decision: it returns the port's error
    // before any receipt or operation is recorded, so a retry with the same operation id samples
    // again.
    let sample = runtime.sample_clock().map_err(crate::runtime::RuntimeError::Clock)?;
    let committed = crate::primitive::Committed {
        state: &runtime.state,
        manifest: &runtime.manifest,
    };
    let transition = crate::primitive::primitive_transition(committed, &request, &sample)?;
    if transition.decision == "pass" {
        return Ok(finalize::commit_prepared_mutation(runtime, request, current_snapshot, transition, screen)?);
    }
    let extra_check = &["semantic-state-transition", "fail"];
    Ok(refusal::deny_transition_result(runtime, request, current_snapshot, transition, extra_check)?)
}

pub(crate) struct EvidenceValuesInput<'a> {
    pub(crate) request: &'a crate::request::CoordinationRequest,
    pub(crate) receipt: &'a crate::receipt::CoordinationReceipt,
    pub(crate) token: Option<&'a crate::tokens::FencingToken>,
    pub(crate) snapshot: &'a crate::snapshot::CoordinationStateSnapshot,
    pub(crate) assertions: &'a [crate::assertion::CoordinationStatusAssertion],
    pub(crate) read: Option<&'a crate::registry::RaftReadReceipt>,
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
        let epoch = crate::registry::INITIAL_CONSENSUS_ENGINE_EPOCH;
        if let Ok(normalized) = crate::registry::normalized_raft_read_receipt_value(read, epoch) {
            values.push(normalized);
        }
    }
    values.extend(input.assertions.iter().map(|assertion| assertion.value.clone()));
    values
}
