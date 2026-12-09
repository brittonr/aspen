//! Byte parity with the `molten` shell before extraction, against the captures in `goldens.rs`.

use molten_preserves_core::fault::*;

use super::cases::*;
use super::goldens::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[verify molten.node_runtime.service_fsm_receipts]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_transition_keeps_its_captured_refs_and_decision() {
    let cases = transitions();
    assert_eq!(cases.len(), TRANSITIONS.len());
    for ((label, state, event), (expected_label, prior, next, transition_ref, decision)) in
        cases.iter().zip(TRANSITIONS)
    {
        assert_eq!(label, expected_label);
        let transition = evaluate_transition(state, event).expect(label);
        assert_eq!(transition.prior_state_ref, *prior, "{label} prior state");
        assert_eq!(transition.next_state_ref, *next, "{label} next state");
        assert_eq!(transition.transition_ref, *transition_ref, "{label} transition");
        assert_eq!(transition.decision, *decision, "{label} decision");
        assert_eq!(molten_preserves_core::build::canonical_hash(&transition.value), *transition_ref, "{label} value");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_rejection_keeps_its_captured_shell_message_and_class() {
    let cases = rejections();
    assert_eq!(cases.len(), REJECTIONS.len());
    for ((label, state, event), (expected_label, message)) in cases.iter().zip(REJECTIONS) {
        assert_eq!(label, expected_label);
        let error = evaluate_transition(state, event).expect_err(label);
        assert_eq!(error.failure_kind(), FailureKind::InvalidHarness, "{label} class");
        assert_eq!(error.to_string(), *message, "{label} message");
    }
}
