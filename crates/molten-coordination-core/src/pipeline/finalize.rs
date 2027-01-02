//! Committing a passing primitive transition: propose the intent, bind the fencing token to the
//! commit receipt, and reflect the status assertion only after the commit.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::CommandScreen;

pub(super) fn commit_prepared_mutation<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request: crate::petition::ControlRequest,
    before_snapshot: crate::capture::ControlStateSnapshot,
    transition: crate::mechanics::PrimitiveTransitionResult,
    screen: &dyn CommandScreen,
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    let intent = super::proposal::commit_intent_for(&request, &before_snapshot, &transition)?;
    let proposal = super::proposal::propose_change(runtime, &request, &intent, screen)?;
    if proposal.decision != "pass" {
        let diagnostics = vec!["control-plane commit denied for coordination mutation".to_owned()];
        let check = &["control-plane-commit", "fail"];
        return super::refusal::deny_result(runtime, request, before_snapshot, diagnostics, check);
    }
    record_success(runtime, Success {
        request,
        before_snapshot,
        transition,
        intent,
        proposal,
    })
}

struct Success {
    request: crate::petition::ControlRequest,
    before_snapshot: crate::capture::ControlStateSnapshot,
    transition: crate::mechanics::PrimitiveTransitionResult,
    intent: super::proposal::CommitIntent,
    proposal: crate::roster::ControlRegistryProposal,
}

struct SuccessParts {
    token: Option<crate::tokens::FencingToken>,
    receipt: crate::voucher::ControlReceipt,
    assertion: crate::projection::ControlStatusAssertion,
}

fn pass_checks(transition: &crate::mechanics::PrimitiveTransitionResult) -> Vec<(&'static str, &'static str)> {
    let mut checks = vec![
        ("coordination-request-bound", "pass"),
        ("control-plane-command", "pass"),
        ("commit-receipt-bound", "pass"),
        ("idempotency-bound", "pass"),
        ("authority-policy-resource", "pass"),
        ("dataspace-reflection-after-commit", "pass"),
        ("normalized-consensus-evidence", "pass"),
        ("active-engine-epoch-bound", "pass"),
        ("primitive-transition-core", "pass"),
        ("transition-kind-advance", "pass"),
        ("status-assertion-ref-bound", "pass"),
    ];
    checks.extend(transition.checks.iter().copied());
    checks
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The status assertion binds the control-plane commit receipt, so the coordination receipt lists
/// the exact ref of the assertion that is emitted.
fn success_parts<C>(
    runtime: &crate::machine::ControlRuntime<C>,
    success: &Success,
    committed: (&crate::committed::ControlState, &crate::capture::ControlStateSnapshot),
    token: Option<crate::tokens::FencingToken>,
) -> crate::denial::Result<SuccessParts> {
    let Success {
        request, transition, ..
    } = success;
    let (state, snapshot) = committed;
    let proposal_ref = &success.proposal.commit_receipt.receipt_ref;
    let base = if token.is_some() {
        crate::gatekeeping::status_fact_for(state, &runtime.manifest, crate::gatekeeping::ServiceKey {
            service: &request.service,
            key: &request.key,
        })?
    } else {
        transition.status_fact.clone()
    };
    let fact = crate::gatekeeping::engine_status_fact(
        &runtime.raft.manifest,
        crate::gatekeeping::active_engine_epoch(),
        &base,
    );
    let assertion = super::observe::status_assertion_for(request, &fact, super::observe::StatusAssertionRefs {
        state_ref: &snapshot.state_ref,
        control_plane_receipt_ref: proposal_ref,
    })?;
    let assertion_refs = vec![assertion.assertion_ref.clone()];
    let output_refs = crate::gatekeeping::transition_output_refs(core::slice::from_ref(&fact))?;
    let token_ref = token.as_ref().map(|item| item.token_ref.as_str());
    let receipt_value = crate::voucher::control_receipt_value(crate::voucher::ReceiptValueInput {
        decision: "pass",
        service: &request.service,
        operation: &request.operation,
        read_consistency_mode: &request.read_consistency_mode,
        request_ref: &request.request_ref,
        raft_receipt_ref: Some(proposal_ref),
        token_ref,
        state_ref: &snapshot.state_ref,
        transition: crate::voucher::ReceiptTransitionInput {
            kind: crate::voucher::TRANSITION_KIND_ADVANCE,
            before_state_ref: &success.before_snapshot.state_ref,
            after_state_ref: Some(&snapshot.state_ref),
            preserved_state_ref: None,
            output_refs: &output_refs,
            control_plane_intent_ref: Some(proposal_ref),
            prior_receipt_ref: None,
        },
        dataspace_assertion_refs: &assertion_refs,
        diagnostics: &[],
        checks: &pass_checks(transition),
    })?;
    let receipt = crate::voucher::parse_control_receipt(&receipt_value)?;
    debug_assert_eq!(receipt.decision, "pass");
    debug_assert_eq!(assertion_refs.len(), 1);
    Ok(SuccessParts {
        token,
        receipt,
        assertion,
    })
}

fn success_values(
    success: &Success,
    parts: &SuccessParts,
    snapshot: &crate::capture::ControlStateSnapshot,
) -> crate::denial::Result<Vec<molten_preserves_core::model::PackedValue>> {
    let proposal = &success.proposal;
    let mut evidence_values = vec![
        proposal.envelope.value.clone(),
        proposal.commit_receipt.value.clone(),
        proposal.registry_receipt.value.clone(),
    ];
    if let Some(log_entry) = &proposal.log_entry {
        evidence_values.push(log_entry.value.clone());
    }
    let epoch = crate::roster::INITIAL_CONSENSUS_ENGINE_EPOCH;
    evidence_values.push(crate::roster::normalized_raft_commit_receipt_value(&proposal.commit_receipt, epoch)?);
    evidence_values.extend(proposal.predicates.iter().map(|value| value.value.clone()));
    evidence_values.push(success.intent.value.clone());
    if success.intent.unbound_snapshot.state_ref != snapshot.state_ref {
        evidence_values.push(success.intent.unbound_snapshot.value.clone());
    }
    evidence_values.extend(super::evidence_values_for(super::EvidenceValuesInput {
        request: &success.request,
        receipt: &parts.receipt,
        token: parts.token.as_ref(),
        snapshot,
        assertions: core::slice::from_ref(&parts.assertion),
        read: None,
    }));
    debug_assert!(evidence_values.len() >= 5);
    debug_assert!(!snapshot.state_ref.is_empty());
    Ok(evidence_values)
}

fn record_success<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    success: Success,
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    runtime.advance_sequence()?;
    let commit_receipt_ref = success.proposal.commit_receipt.receipt_ref.clone();
    let mut state = success.transition.after_state.clone();
    let token = success
        .transition
        .token_claim
        .as_ref()
        .map(|claim| crate::tokens::bind_token_claim(&mut state, claim, &commit_receipt_ref))
        .transpose()?;
    let snapshot = crate::capture::snapshot_from_state(&state)?;
    let parts = success_parts(runtime, &success, (&state, &snapshot), token)?;
    runtime.state = state;
    let evidence_values = success_values(&success, &parts, &snapshot)?;
    if let Some(token) = &parts.token {
        runtime.tokens.push(token.clone());
    }
    runtime.receipts.push(parts.receipt.clone());
    runtime.assertions.push(parts.assertion.clone());
    let result = crate::machine::ControlApplyResult {
        receipt: parts.receipt,
        request: success.request.clone(),
        token: parts.token,
        state_snapshot: snapshot,
        assertions: vec![parts.assertion],
        raft_commit_ref: Some(commit_receipt_ref),
        raft_read_receipt: None,
        evidence_values,
        time_sample: success.transition.time_sample.clone(),
    };
    runtime.applied_operations.insert(success.request.operation_id_ref.clone(), result.clone());
    debug_assert_eq!(result.receipt.decision, "pass");
    debug_assert!(result.raft_commit_ref.is_some());
    Ok(result)
}
