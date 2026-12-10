//! Coordination reads: observations of committed state served by the in-process control registry.

use molten_preserves_core::bounded::PushLimited;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The status assertion binding `fact` to `state_ref` and the control-plane receipt it was observed
/// under.
pub(crate) fn status_assertion_for(
    request: &crate::petition::CoordinationRequest,
    fact: &molten_preserves_core::model::PackedValue,
    state_ref: &str,
    control_plane_receipt_ref: &str,
) -> crate::denial::Result<crate::projection::CoordinationStatusAssertion> {
    let value = crate::projection::coordination_status_assertion_value(crate::projection::StatusAssertionInput {
        service: &request.service,
        key: &request.key,
        read_consistency_mode: &request.read_consistency_mode,
        fact,
        state_ref,
        control_plane_receipt_ref,
    })?;
    crate::projection::parse_coordination_status_assertion(&value)
}

pub(super) fn apply_coordination_read<C>(
    runtime: &mut crate::machine::CoordinationRuntime<C>,
    request: crate::petition::CoordinationRequest,
) -> crate::denial::Result<crate::machine::CoordinationApplyResult> {
    let read = crate::roster::read_control_registry(&crate::roster::ControlRegistryReadInput {
        runtime: &runtime.raft,
        read_consistency_mode: request.read_consistency_mode.clone(),
        namespace: crate::gatekeeping::coordination_namespace(&request.service),
        name: request.key.clone(),
        authority_refs: request.authority_refs.clone(),
        resource_refs: request.resource_refs.clone(),
    })?;
    let snapshot = crate::capture::snapshot_from_state(&runtime.state)?;
    let decision = if read.decision == "pass" { "pass" } else { "deny" };
    let fact = crate::gatekeeping::status_fact_for(&runtime.state, &runtime.manifest, &request.service, &request.key)?;
    let fact = crate::gatekeeping::engine_status_fact(
        &runtime.raft.manifest,
        crate::gatekeeping::active_engine_epoch(),
        &fact,
    );
    let assertions = if decision == "pass" {
        vec![status_assertion_for(
            &request,
            &fact,
            &snapshot.state_ref,
            &read.receipt_ref,
        )?]
    } else {
        Vec::new()
    };
    let diagnostics = read_denial_diagnostics(decision, read.diagnostics.clone())?;
    let assertion_refs = assertions.iter().map(|assertion| assertion.assertion_ref.clone()).collect::<Vec<_>>();
    let output_refs = crate::gatekeeping::transition_output_refs(core::slice::from_ref(&fact))?;
    let receipt_value = crate::voucher::coordination_receipt_value(crate::voucher::ReceiptValueInput {
        decision,
        service: &request.service,
        operation: &request.operation,
        read_consistency_mode: &request.read_consistency_mode,
        request_ref: &request.request_ref,
        raft_receipt_ref: Some(&read.receipt_ref),
        token_ref: None,
        state_ref: &snapshot.state_ref,
        transition: crate::voucher::ReceiptTransitionInput {
            kind: crate::voucher::TRANSITION_KIND_READ_OBSERVE,
            before_state_ref: &snapshot.state_ref,
            after_state_ref: None,
            preserved_state_ref: Some(&snapshot.state_ref),
            output_refs: &output_refs,
            control_plane_intent_ref: Some(&read.receipt_ref),
            prior_receipt_ref: None,
        },
        dataspace_assertion_refs: &assertion_refs,
        diagnostics: &diagnostics,
        checks: &read_receipt_checks(&request.read_consistency_mode, decision),
    })?;
    let receipt = crate::voucher::parse_coordination_receipt(&receipt_value)?;
    Ok(finish_read(runtime, ReadOutcome {
        request,
        read,
        snapshot,
        receipt,
        assertions,
    }))
}

/// v2 replaces the v1 `read-index-bound` check, which passed for every linearizable read although
/// no read index was taken: `committed-state-bound` passes only for an admitted `local-committed`
/// registry read.
fn read_receipt_checks(read_consistency_mode: &str, decision: &str) -> [(&'static str, &'static str); 8] {
    let is_committed = read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED && decision == "pass";
    let committed_state_bound = if is_committed { "pass" } else { "diagnostic" };
    let local_stale = if read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_STALE {
        "pass"
    } else {
        "diagnostic"
    };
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
    request: crate::petition::CoordinationRequest,
    read: crate::roster::RaftReadReceipt,
    snapshot: crate::capture::CoordinationStateSnapshot,
    receipt: crate::voucher::CoordinationReceipt,
    assertions: Vec<crate::projection::CoordinationStatusAssertion>,
}

fn finish_read<C>(
    runtime: &mut crate::machine::CoordinationRuntime<C>,
    outcome: ReadOutcome,
) -> crate::machine::CoordinationApplyResult {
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
    let result = crate::machine::CoordinationApplyResult {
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
    result
}
