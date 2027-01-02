//! The receipt validator denies malformed transitions and receipts with the shell's messages.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const TRANSITION_ARITY: u64 = 11;
const RECEIPT_ARITY: u64 = 5;

fn with_field(value: &PackedValue, label: &str, arity: u64, index: usize, field: PackedValue) -> PackedValue {
    let mut fields = value.symbol_record_fields(label, arity).expect("record").to_vec();
    fields[index] = field;
    record(label, fields)
}

fn spawn() -> (TransitionRecord, TransitionReceipt) {
    let (_, input) = transitions::transition_inputs().remove(0);
    (transition_record(&input).expect("record"), transition_receipt(&input).expect("receipt"))
}

fn assert_denial(case: &str, transition: &PackedValue, receipt: &PackedValue, expected_ref: Option<&str>) {
    let error = validate_transition_receipt(transition, receipt, expected_ref).expect_err(case);
    assert_eq!(error.shell_display(), golden_denial(case), "denial drift for {case}");
}

fn transition_cases() -> Vec<(&'static str, usize, PackedValue)> {
    let state =
        |to: &str| record("state", vec![record("from", vec![string("declared")]), record("to", vec![string(to)])]);
    // `cref(b"a")` (`blake3:1776…`) sorts after `cref(b"z")` (`blake3:1104…`): a descending pair.
    let unsorted = sequence(vec![string(cref(b"a")), string(cref(b"z"))]);
    assert!(cref(b"a") > cref(b"z"));
    assert_eq!(TRANSITION_ARITY, 11);
    vec![
        ("transition.schema", 0, string("wrong-schema")),
        ("transition.entity-arity", 1, record("entity", vec![string("actor")])),
        ("transition.entity-kind", 1, record("entity", vec![string("robot"), string("x")])),
        ("transition.entity-id-symbol", 1, record("entity", vec![string("actor"), symbol("x")])),
        ("transition.state", 2, state("flying")),
        ("transition.action-symbol", 3, record("action", vec![symbol("spawn")])),
        ("transition.action-unknown", 3, record("action", vec![string("jump")])),
        ("transition.cause-blank", 4, record("cause", vec![string(" ")])),
        ("transition.policy-not-sequence", 5, record("policy", vec![string("x")])),
        ("transition.policy-set", 5, record("policy", vec![PackedValue::Set(Default::default())])),
        ("transition.policy-item", 5, record("policy", vec![sequence(vec![symbol("x")])])),
        ("transition.policy-unsorted", 5, record("policy", vec![unsorted])),
        ("transition.supervisor-bare", 8, record("supervisor", vec![string(cref(b"s"))])),
        (
            "transition.supervisor-bad-ref",
            8,
            record("supervisor", vec![record("some", vec![string("blake3:short")])]),
        ),
        ("transition.step-string", 9, record("logical-step", vec![string("1")])),
        ("transition.step-negative", 9, record("logical-step", vec![PackedValue::from(-1_i64)])),
        ("transition.step-huge", 9, record("logical-step", vec![PackedValue::from(u128::from(u64::MAX) + 1)])),
        ("transition.checks", 10, record("checks", Vec::new())),
    ]
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn malformed_transitions_deny_with_the_shell_messages() {
    let (transition, receipt) = spawn();
    assert_denial("transition.label", &record("other", Vec::new()), &receipt.value, None);
    for (case, index, field) in transition_cases() {
        let tampered = with_field(&transition.value, "lifecycle-transition-v1", TRANSITION_ARITY, index, field);
        assert_denial(case, &tampered, &receipt.value, None);
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn malformed_receipts_deny_with_the_shell_messages() {
    let (transition, receipt) = spawn();
    let many = (0..33).map(|index| string(format!("d{index}"))).collect();
    let cases = [
        ("receipt.schema", 0, string("wrong")),
        ("receipt.transition-ref", 1, record("transition", vec![string("not-a-ref")])),
        ("receipt.decision", 2, record("decision", vec![string("maybe")])),
        ("receipt.diagnostics-bound", 3, record("diagnostics", vec![sequence(many)])),
        ("receipt.checks", 4, record("checks", Vec::new())),
    ];
    let label = "lifecycle-transition-receipt-v1";
    assert_denial("receipt.label", &transition.value, &record(label, Vec::new()), None);
    for (case, index, field) in cases {
        let tampered = with_field(&receipt.value, label, RECEIPT_ARITY, index, field);
        assert_denial(case, &transition.value, &tampered, None);
    }
    assert_denial("receipt.hash", &transition.value, &receipt.value, Some(&cref(b"other")));
    let (_, jump) = transitions::transition_inputs().remove(1);
    let other = transition_record(&jump).expect("other transition");
    assert_denial("receipt.transition-mismatch", &other.value, &receipt.value, None);
}
