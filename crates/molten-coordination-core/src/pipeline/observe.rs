//! Coordination reads: observations of committed state served by the in-process control registry.

use molten_preserves_core::bounded::PushLimited;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) struct StatusAssertionRefs<'a> {
    pub(crate) state_ref: &'a str,
    pub(crate) control_plane_receipt_ref: &'a str,
}

/// The status assertion binding `fact` to `state_ref` and the control-plane receipt it was observed
/// under.
pub(crate) fn status_assertion_for(
    request: &crate::petition::ControlRequest,
    fact: &molten_preserves_core::model::PackedValue,
    refs: StatusAssertionRefs<'_>,
) -> crate::denial::Result<crate::projection::ControlStatusAssertion> {
    let value = crate::projection::control_status_assertion_value(crate::projection::StatusAssertionInput {
        service: &request.service,
        key: &request.key,
        read_consistency_mode: &request.read_consistency_mode,
        fact,
        state_ref: refs.state_ref,
        control_plane_receipt_ref: refs.control_plane_receipt_ref,
    })?;
    crate::projection::parse_control_status_assertion(&value)
}

pub(super) fn apply_control_read<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request: crate::petition::ControlRequest,
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    let read = crate::roster::read_control_registry(&crate::roster::ControlRegistryReadInput {
        runtime: &runtime.raft,
        read_consistency_mode: request.read_consistency_mode.clone(),
        namespace: crate::gatekeeping::control_namespace(&request.service),
        name: request.key.clone(),
        authority_refs: request.authority_refs.clone(),
        resource_refs: request.resource_refs.clone(),
    })?;
    let snapshot = crate::capture::snapshot_from_state(&runtime.state)?;
    let decision = if read.decision == "pass" { "pass" } else { "deny" };
    let key = crate::gatekeeping::ServiceKey {
        service: &request.service,
        key: &request.key,
    };
    let raw_fact = crate::gatekeeping::status_fact_for(&runtime.state, &runtime.manifest, key)?;
    let fact = crate::gatekeeping::engine_status_fact(
        &runtime.raft.manifest,
        crate::gatekeeping::active_engine_epoch(),
        &raw_fact,
    );
    let assertions = if decision == "pass" {
        vec![status_assertion_for(&request, &fact, StatusAssertionRefs {
            state_ref: &snapshot.state_ref,
            control_plane_receipt_ref: &read.receipt_ref,
        })?]
    } else {
        Vec::new()
    };
    let diagnostics = read_denial_diagnostics(decision, read.diagnostics.clone())?;
    let assertion_refs = assertions.iter().map(|assertion| assertion.assertion_ref.clone()).collect::<Vec<_>>();
    let output_refs = crate::gatekeeping::transition_output_refs(core::slice::from_ref(&fact))?;
    let receipt_value = crate::voucher::control_receipt_value(crate::voucher::ReceiptValueInput {
        decision,
        service: &request.service,
        operation: &request.operation,
        read_consistency_mode: &request.read_consistency_mode,
        request_ref: &request.request_ref,
        raft_receipt_ref: Some(&read.receipt_ref),
        token_ref: None,
        state_ref: &snapshot.state_ref,
        transition: read_transition_input(&snapshot, &read, &output_refs),
        dataspace_assertion_refs: &assertion_refs,
        diagnostics: &diagnostics,
        checks: &read_receipt_checks(ReadReceiptOutcome {
            read_consistency_mode: &request.read_consistency_mode,
            decision,
        }),
    })?;
    let receipt = crate::voucher::parse_control_receipt(&receipt_value)?;
    debug_assert_eq!(receipt.decision, decision);
    debug_assert_eq!(assertions.len(), usize::from(decision == "pass"));
    Ok(finish_read(runtime, ReadOutcome {
        request,
        read,
        snapshot,
        receipt,
        assertions,
    }))
}

fn read_transition_input<'a>(
    snapshot: &'a crate::capture::ControlStateSnapshot,
    read: &'a crate::roster::RaftReadReceipt,
    output_refs: &'a [String],
) -> crate::voucher::ReceiptTransitionInput<'a> {
    crate::voucher::ReceiptTransitionInput {
        kind: crate::voucher::TRANSITION_KIND_READ_OBSERVE,
        before_state_ref: &snapshot.state_ref,
        after_state_ref: None,
        preserved_state_ref: Some(&snapshot.state_ref),
        output_refs,
        control_plane_intent_ref: Some(&read.receipt_ref),
        prior_receipt_ref: None,
    }
}

struct ReadReceiptOutcome<'a> {
    read_consistency_mode: &'a str,
    decision: &'a str,
}

/// v2 replaces the v1 `read-index-bound` check, which passed for every linearizable read although
/// no read index was taken: `committed-state-bound` passes only for an admitted `local-committed`
/// registry read.
fn read_receipt_checks(outcome: ReadReceiptOutcome<'_>) -> [(&'static str, &'static str); 8] {
    let is_committed =
        outcome.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED && outcome.decision == "pass";
    let committed_state_bound = if is_committed { "pass" } else { "diagnostic" };
    let local_stale = if outcome.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_STALE {
        "pass"
    } else {
        "diagnostic"
    };
    debug_assert!(!outcome.read_consistency_mode.is_empty());
    debug_assert!(!outcome.decision.is_empty());
    [
        ("coordination-request-bound", "pass"),
        ("read-consistency-declared", "pass"),
        ("committed-state-bound", committed_state_bound),
        ("local-stale-non-authoritative", local_stale),
        ("control-plane-command", "pass"),
        ("normalized-consensus-evidence", "pass"),
        ("active-engine-epoch-bound", "pass"),
        ("transition-kind-read-observe", "pass"),
    ]
}

fn read_denial_diagnostics(decision: &str, mut diagnostics: Vec<String>) -> crate::denial::Result<Vec<String>> {
    if decision != "pass" && diagnostics.is_empty() {
        let diagnostic = "coordination registry read denied".to_owned();
        diagnostics.push_limited(diagnostic, crate::vocab::MAX_COORDINATION_DIAGNOSTICS, "coordination diagnostics")?;
    }
    Ok(diagnostics)
}

struct ReadOutcome {
    request: crate::petition::ControlRequest,
    read: crate::roster::RaftReadReceipt,
    snapshot: crate::capture::ControlStateSnapshot,
    receipt: crate::voucher::ControlReceipt,
    assertions: Vec<crate::projection::ControlStatusAssertion>,
}

fn finish_read<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    outcome: ReadOutcome,
) -> crate::machine::ControlApplyResult {
    let ReadOutcome {
        request,
        read,
        snapshot,
        receipt,
        assertions,
    } = outcome;
    let evidence_values = super::evidence_values_for(super::EvidenceValuesInput {
        request: &request,
        receipt: &receipt,
        token: None,
        snapshot: &snapshot,
        assertions: &assertions,
        read: Some(&read),
    });
    let result = crate::machine::ControlApplyResult {
        receipt: receipt.clone(),
        request: request.clone(),
        token: None,
        state_snapshot: snapshot,
        assertions: assertions.clone(),
        raft_commit_ref: None,
        raft_read_receipt: Some(read),
        evidence_values,
        time_sample: None,
    };
    runtime.receipts.push(receipt);
    runtime.assertions.extend(assertions);
    runtime.applied_operations.insert(request.operation_id_ref.clone(), result.clone());
    debug_assert!(result.raft_read_receipt.is_some());
    debug_assert!(result.raft_commit_ref.is_none());
    result
}
