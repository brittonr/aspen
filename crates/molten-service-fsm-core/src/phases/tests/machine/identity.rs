//! Transition receipt determinism, evidence drift and tamper detection.

use molten_preserves_core::model::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn assert_drift_changes_lifecycle_evidence(
    label: &str,
    base_record: &TransitionRecord,
    base_receipt: &TransitionReceipt,
    drifted: &TransitionInput,
) {
    let drifted_record = transition_record(drifted).expect("drifted transition record");
    let drifted_receipt = transition_receipt(drifted).expect("drifted transition receipt");

    assert_ne!(base_record.transition_ref, drifted_record.transition_ref, "transition ref must change for {label}");
    assert_ne!(base_receipt.receipt_ref, drifted_receipt.receipt_ref, "receipt ref must change for {label}");
}

pub(super) struct LifecycleReceiptTestInput<'a> {
    pub(super) transition_ref: &'a str,
    pub(super) decision: &'a str,
    pub(super) diagnostics: &'a [String],
    pub(super) checks: PackedValue,
}

pub(super) fn lifecycle_receipt_value_for_test(input: LifecycleReceiptTestInput<'_>) -> PackedValue {
    let field = |label: &str, text: &str| PackedValue::symbol_record(label, vec![PackedValue::string(text)]);
    let diagnostics = input.diagnostics.iter().map(|diagnostic| PackedValue::string(diagnostic)).collect();
    PackedValue::symbol_record("lifecycle-transition-receipt-v1", vec![
        PackedValue::string(molten_preserves_core::schema::LIFECYCLE_TRANSITION_RECEIPT_SCHEMA),
        field("transition", input.transition_ref),
        field("decision", input.decision),
        PackedValue::symbol_record("diagnostics", vec![PackedValue::Sequence(diagnostics)]),
        input.checks,
    ])
}

fn lifecycle_tampered_checks_value() -> PackedValue {
    PackedValue::symbol_record("checks", vec![PackedValue::Boolean(false), PackedValue::Sequence(Vec::new())])
}

#[test]
fn lifecycle_receipts_are_deterministic_for_identical_inputs() {
    // r[verify molten.lifecycle_state_machine_proof.receipt_determinism]
    // r[verify molten.lifecycle_state_machine_proof.receipt_evidence_binding]
    let input = deterministic_lifecycle_input();
    let first_record = transition_record(&input).expect("first transition record");
    let second_record = transition_record(&input).expect("second transition record");
    let first_receipt = transition_receipt(&input).expect("first transition receipt");
    let second_receipt = transition_receipt(&input).expect("second transition receipt");
    let validation =
        validate_transition_receipt(&first_record.value, &first_receipt.value, Some(&first_receipt.receipt_ref))
            .expect("receipt validation");

    assert_eq!(first_record, second_record);
    assert_eq!(first_receipt, second_receipt);
    assert_eq!(validation.transition_ref, first_record.transition_ref);
    assert_eq!(validation.receipt_ref, first_receipt.receipt_ref);
    assert_eq!(validation.decision, first_receipt.decision);
    assert_eq!(validation.diagnostics, first_receipt.diagnostics);
    assert_eq!(validation.value, first_receipt.value);
    assert_eq!(transition_value(&input).expect("transition value"), first_record.value);
}

#[test]
fn lifecycle_input_drift_changes_transition_or_receipt_evidence() {
    // r[verify molten.lifecycle_state_machine_proof.receipt_determinism]
    let input = deterministic_lifecycle_input();
    let base_record = transition_record(&input).expect("base transition record");
    let base_receipt = transition_receipt(&input).expect("base transition receipt");

    let mut changed_state = input.clone();
    changed_state.to_state = State::Degraded;
    changed_state.action = Action::Degrade;
    assert_drift_changes_lifecycle_evidence("state", &base_record, &base_receipt, &changed_state);

    let mut changed_action = input.clone();
    changed_action.action = Action::SupervisorDecision;
    assert_drift_changes_lifecycle_evidence("action", &base_record, &base_receipt, &changed_action);

    let mut changed_cause = input.clone();
    changed_cause.cause = "drifted-cause".to_owned();
    assert_drift_changes_lifecycle_evidence("cause", &base_record, &base_receipt, &changed_cause);

    let mut changed_refs = input.clone();
    changed_refs.policy_refs = vec![content_ref_from_bytes(b"drifted-policy")];
    assert_drift_changes_lifecycle_evidence("refs", &base_record, &base_receipt, &changed_refs);

    let mut changed_supervisor = input.clone();
    changed_supervisor.supervisor_ref = Some(content_ref_from_bytes(b"drifted-supervisor"));
    assert_drift_changes_lifecycle_evidence("supervisor", &base_record, &base_receipt, &changed_supervisor);

    let mut changed_step = input.clone();
    changed_step.logical_step += 1;
    assert_drift_changes_lifecycle_evidence("logical step", &base_record, &base_receipt, &changed_step);
}

#[test]
fn lifecycle_receipt_validator_rejects_tampered_evidence_bindings() {
    // r[verify molten.lifecycle_state_machine_proof.receipt_evidence_binding]
    let input = matrix_transition_input(State::Declared, State::Ready, matching_action_for_target(State::Ready));
    let transition = transition_record(&input).expect("transition record");
    let receipt = transition_receipt(&input).expect("transition receipt");
    validate_transition_receipt(&transition.value, &receipt.value, Some(&receipt.receipt_ref))
        .expect("original denial receipt validates");
    let checks = crate::phases::values::lifecycle_checks;

    let wrong_transition_ref = content_ref_from_bytes(b"wrong-transition");
    let tampered_transition = lifecycle_receipt_value_for_test(LifecycleReceiptTestInput {
        transition_ref: &wrong_transition_ref,
        decision: &receipt.decision,
        diagnostics: &receipt.diagnostics,
        checks: checks(),
    });
    assert_error_contains(
        validate_transition_receipt(&transition.value, &tampered_transition, None)
            .expect_err("wrong transition ref denied"),
        "lifecycle receipt transition ref mismatch",
    );

    let tampered_decision = lifecycle_receipt_value_for_test(LifecycleReceiptTestInput {
        transition_ref: &receipt.transition_ref,
        decision: "pass",
        diagnostics: &receipt.diagnostics,
        checks: checks(),
    });
    assert_error_contains(
        validate_transition_receipt(&transition.value, &tampered_decision, None).expect_err("wrong decision denied"),
        "lifecycle receipt decision mismatch",
    );

    let tampered_diagnostics = lifecycle_receipt_value_for_test(LifecycleReceiptTestInput {
        transition_ref: &receipt.transition_ref,
        decision: &receipt.decision,
        diagnostics: &[],
        checks: checks(),
    });
    assert_error_contains(
        validate_transition_receipt(&transition.value, &tampered_diagnostics, None)
            .expect_err("dropped diagnostics denied"),
        "lifecycle receipt diagnostics mismatch",
    );

    let tampered_checks = lifecycle_receipt_value_for_test(LifecycleReceiptTestInput {
        transition_ref: &receipt.transition_ref,
        decision: &receipt.decision,
        diagnostics: &receipt.diagnostics,
        checks: lifecycle_tampered_checks_value(),
    });
    assert_error_contains(
        validate_transition_receipt(&transition.value, &tampered_checks, None).expect_err("tampered checks denied"),
        "lifecycle receipt checks mismatch",
    );
}
