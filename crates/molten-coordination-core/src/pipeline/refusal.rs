//! Denials that preserve committed state, duplicate-operation replay, and conflicting duplicates.

use molten_preserves_core::bounded::PushLimited;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) fn deny_result<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request: crate::petition::ControlRequest,
    snapshot: crate::capture::ControlStateSnapshot,
    diagnostics: Vec<String>,
    extra_check: &[&'static str; 2],
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    let committed = crate::mechanics::Committed {
        state: &runtime.state,
        manifest: &runtime.manifest,
    };
    let transition = crate::mechanics::primitive_denial_transition(committed, &request, diagnostics)?;
    deny_transition_result(runtime, request, snapshot, transition, extra_check)
}

pub(crate) fn deny_transition_result<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request: crate::petition::ControlRequest,
    snapshot: crate::capture::ControlStateSnapshot,
    transition: crate::mechanics::PrimitiveTransitionResult,
    extra_check: &[&'static str; 2],
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    let input = DenialTransitionInput {
        request,
        snapshot,
        transition,
        extra_check,
        record_operation: true,
    };
    finish_denial_transition(runtime, input)
}

struct DenialTransitionInput<'a> {
    request: crate::petition::ControlRequest,
    snapshot: crate::capture::ControlStateSnapshot,
    transition: crate::mechanics::PrimitiveTransitionResult,
    extra_check: &'a [&'static str; 2],
    record_operation: bool,
}

// r[impl molten.coordination_state_machine_proof.transition_receipt_binding]
fn finish_denial_transition<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    input: DenialTransitionInput<'_>,
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    let DenialTransitionInput {
        request,
        snapshot,
        transition,
        extra_check,
        record_operation,
    } = input;
    let mut checks = vec![
        ("coordination-request-bound", "pass"),
        ("control-plane-command", "pass"),
        ("deny-before-side-effects", "pass"),
        ("primitive-transition-core", "pass"),
        ("preserved-state-bound", "pass"),
    ];
    checks.extend(transition.checks.iter().copied());
    checks.push((extra_check[0], extra_check[1]));
    let output_refs = crate::gatekeeping::transition_output_refs(&transition.output_facts)?;
    let receipt_value = crate::voucher::control_receipt_value(crate::voucher::ReceiptValueInput {
        decision: "deny",
        service: &request.service,
        operation: &request.operation,
        read_consistency_mode: &request.read_consistency_mode,
        request_ref: &request.request_ref,
        raft_receipt_ref: None,
        token_ref: None,
        state_ref: &snapshot.state_ref,
        transition: preserved_transition(PreservedTransitionSpec {
            kind: &transition.kind,
            state_ref: &snapshot.state_ref,
            output_refs: &output_refs,
            prior_receipt_ref: None,
        }),
        dataspace_assertion_refs: &[],
        diagnostics: &transition.diagnostics,
        checks: &checks,
    })?;
    let receipt = crate::voucher::parse_control_receipt(&receipt_value)?;
    let evidence_values = super::evidence_values_for(super::EvidenceValuesInput {
        request: &request,
        receipt: &receipt,
        token: None,
        snapshot: &snapshot,
        assertions: &[],
        read: None,
    });
    let result = crate::machine::ControlApplyResult {
        receipt: receipt.clone(),
        request: request.clone(),
        token: None,
        state_snapshot: snapshot,
        assertions: Vec::new(),
        raft_commit_ref: None,
        raft_read_receipt: None,
        evidence_values,
        time_sample: None,
    };
    runtime.receipts.push(receipt);
    if record_operation {
        runtime.applied_operations.insert(request.operation_id_ref.clone(), result.clone());
    }
    debug_assert_eq!(result.receipt.decision, "deny");
    debug_assert!(result.token.is_none());
    Ok(result)
}

struct PreservedTransitionSpec<'a> {
    kind: &'a str,
    state_ref: &'a str,
    output_refs: &'a [String],
    prior_receipt_ref: Option<&'a str>,
}

/// A transition that leaves `state_ref` in place.
fn preserved_transition<'a>(spec: PreservedTransitionSpec<'a>) -> crate::voucher::ReceiptTransitionInput<'a> {
    crate::voucher::ReceiptTransitionInput {
        kind: spec.kind,
        before_state_ref: spec.state_ref,
        after_state_ref: None,
        preserved_state_ref: Some(spec.state_ref),
        output_refs: spec.output_refs,
        control_plane_intent_ref: None,
        prior_receipt_ref: spec.prior_receipt_ref,
    }
}

// r[impl molten.coordination_state_machine_proof.replay_transition_kind]
pub(crate) fn replay_or_conflicting_duplicate<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request: crate::petition::ControlRequest,
    snapshot: crate::capture::ControlStateSnapshot,
    existing: crate::machine::ControlApplyResult,
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    if request.request_ref == existing.request.request_ref {
        return duplicate_replay_result(runtime, request, snapshot, existing);
    }
    let diagnostic = format!(
        "conflicting duplicate operation id {} previously bound request {}",
        request.operation_id_ref, existing.request.request_ref
    );
    let transition = crate::mechanics::PrimitiveTransitionResult {
        kind: crate::voucher::TRANSITION_KIND_CONFLICTING_DUPLICATE.to_owned(),
        decision: "deny".to_owned(),
        before_state: runtime.state.clone(),
        after_state: runtime.state.clone(),
        token_claim: None,
        time_sample: None,
        status_fact: crate::gatekeeping::status_fact_for(
            &runtime.state,
            &runtime.manifest,
            crate::gatekeeping::ServiceKey {
                service: &request.service,
                key: &request.key,
            },
        )?,
        output_facts: vec![existing.receipt.value.clone()],
        diagnostics: vec![diagnostic],
        checks: vec![("duplicate-conflict-denied", "pass")],
        shell_intents: vec![crate::mechanics::SHELL_INTENT_EMIT_RECEIPT.to_owned()],
    };
    let input = DenialTransitionInput {
        request,
        snapshot,
        transition,
        extra_check: &["conflicting-duplicate-operation", "fail"],
        record_operation: false,
    };
    debug_assert_ne!(input.request.request_ref, existing.request.request_ref);
    debug_assert_eq!(input.request.operation_id_ref, existing.request.operation_id_ref);
    finish_denial_transition(runtime, input)
}

// r[impl molten.coordination_state_machine_proof.replay_transition_kind]
fn duplicate_replay_result<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    request: crate::petition::ControlRequest,
    snapshot: crate::capture::ControlStateSnapshot,
    existing: crate::machine::ControlApplyResult,
) -> crate::denial::Result<crate::machine::ControlApplyResult> {
    let output_refs = duplicate_output_refs(&existing)?;
    let diagnostics = vec![format!(
        "duplicate operation replay returned prior receipt {}",
        existing.receipt.receipt_ref
    )];
    let checks = [
        ("coordination-request-bound", "pass"),
        ("control-plane-command", "pass"),
        ("idempotency-bound", "pass"),
        ("duplicate-replay-no-advance", "pass"),
        ("preserved-state-bound", "pass"),
        ("primitive-transition-core", "pass"),
        (crate::mechanics::SHELL_INTENT_REPLAY_OUTPUT, "pass"),
    ];
    let prior = Some(existing.receipt.receipt_ref.as_str());
    let receipt_value = crate::voucher::control_receipt_value(crate::voucher::ReceiptValueInput {
        decision: &existing.receipt.decision,
        service: &request.service,
        operation: &request.operation,
        read_consistency_mode: &request.read_consistency_mode,
        request_ref: &request.request_ref,
        raft_receipt_ref: None,
        token_ref: existing.receipt.token_ref.as_deref(),
        state_ref: &snapshot.state_ref,
        transition: preserved_transition(PreservedTransitionSpec {
            kind: crate::voucher::TRANSITION_KIND_DUPLICATE_REPLAY,
            state_ref: &snapshot.state_ref,
            output_refs: &output_refs,
            prior_receipt_ref: prior,
        }),
        dataspace_assertion_refs: &[],
        diagnostics: &diagnostics,
        checks: &checks,
    })?;
    let receipt = crate::voucher::parse_control_receipt(&receipt_value)?;
    let mut evidence_values = super::evidence_values_for(super::EvidenceValuesInput {
        request: &request,
        receipt: &receipt,
        token: existing.token.as_ref(),
        snapshot: &snapshot,
        assertions: &[],
        read: None,
    });
    evidence_values.push(existing.receipt.value.clone());
    evidence_values.extend(existing.assertions.iter().map(|assertion| assertion.value.clone()));
    let result = crate::machine::ControlApplyResult {
        receipt: receipt.clone(),
        request,
        token: existing.token,
        state_snapshot: snapshot,
        assertions: Vec::new(),
        raft_commit_ref: None,
        raft_read_receipt: None,
        evidence_values,
        time_sample: None,
    };
    runtime.receipts.push(receipt);
    debug_assert_eq!(result.request.request_ref, existing.request.request_ref);
    debug_assert!(result.assertions.is_empty());
    Ok(result)
}

fn duplicate_output_refs(existing: &crate::machine::ControlApplyResult) -> crate::denial::Result<Vec<String>> {
    let label = "coordination duplicate output refs";
    let mut refs = vec![existing.receipt.receipt_ref.clone()];
    if let Some(token) = &existing.token {
        refs.push_limited(token.token_ref.clone(), crate::vocab::MAX_COORDINATION_REFS, label)?;
    }
    for assertion in &existing.assertions {
        refs.push_limited(assertion.assertion_ref.clone(), crate::vocab::MAX_COORDINATION_REFS, label)?;
    }
    Ok(refs)
}
