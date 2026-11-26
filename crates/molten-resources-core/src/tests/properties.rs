//! Bounded Hegel properties for the placement quota, status-isolation, and deletion-gate laws.

use super::support::amounts;
use super::support::capacity;
use super::support::clear_gate;
use super::support::placement_request;
use super::support::ref_for;
use crate::admission::StatusOperationInput;
use crate::admission::validate_status_operation;
use crate::placement::evaluate_placement_fit;
use crate::records::evaluate_deletion_gate;

fn draw_small(tc: &hegel::TestCase, maximum: u64) -> u64 {
    tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(maximum))
}

fn draw_flag(tc: &hegel::TestCase) -> bool {
    tc.draw(hegel::generators::booleans())
}

// Placement admits a request exactly when every dimension fits, and a pass reports the capacity
// left after the request; a denial consumes nothing.
#[hegel::test(test_cases = 64)]
fn hegel_placement_fit_is_the_quota_law(tc: hegel::TestCase) {
    let requested_cpu = draw_small(&tc, 64);
    let requested_memory = draw_small(&tc, 64);
    let available_cpu = draw_small(&tc, 64);
    let available_memory = draw_small(&tc, 64);
    let request =
        placement_request(amounts(requested_cpu, requested_memory), Some(capacity(available_cpu, available_memory)));
    let decision = evaluate_placement_fit(&request).expect("well-formed placement request");
    let does_fit = requested_cpu <= available_cpu && requested_memory <= available_memory;
    if does_fit {
        assert_eq!(decision.decision, "pass");
        assert_eq!(
            decision.quota_consumed,
            Some(amounts(available_cpu - requested_cpu, available_memory - requested_memory))
        );
    } else {
        assert_eq!(decision.decision, "deny");
        assert_eq!(decision.quota_consumed, None);
    }
}

// A status operation passes exactly when it touches no desired-state, finalizer, or authority
// field and carries condition evidence; every violation is reported once.
#[hegel::test(test_cases = 64)]
fn hegel_status_isolation_reports_every_violation(tc: hegel::TestCase) {
    let input = StatusOperationInput {
        current_generation: draw_small(&tc, 3),
        proposed_generation: draw_small(&tc, 3),
        changes_desired_ref: draw_flag(&tc),
        changes_desired_generation: draw_flag(&tc),
        changes_finalizers: draw_flag(&tc),
        changes_authority_metadata: draw_flag(&tc),
        has_status_condition_evidence: draw_flag(&tc),
    };
    let violations = [
        input.changes_desired_ref,
        input.changes_desired_generation && input.proposed_generation != input.current_generation,
        input.changes_finalizers,
        input.changes_authority_metadata,
        !input.has_status_condition_evidence,
    ];
    let violation_count = violations.iter().filter(|is_violated| **is_violated).count();
    let decision = validate_status_operation(&input);
    assert_eq!(decision.diagnostics.len(), violation_count);
    assert_eq!(decision.pass, violation_count == 0);
}

// Deletion is ready exactly when no pin, retention hold, or uncleaned finalizer remains and
// deletion authority is present.
#[hegel::test(test_cases = 64)]
fn hegel_deletion_gate_requires_every_blocker_cleared(tc: hegel::TestCase) {
    let pin_count = draw_small(&tc, 2);
    let hold_count = draw_small(&tc, 2);
    let has_authority = draw_flag(&tc);
    let has_cleanup = draw_flag(&tc);
    let mut input = clear_gate();
    input.pin_refs = (0..pin_count).map(|index| ref_for(&format!("pin-{index}"))).collect();
    input.retention_policy_refs = (0..hold_count).map(|index| ref_for(&format!("hold-{index}"))).collect();
    input.finalizers = vec!["cleanup".to_string()];
    if has_cleanup {
        input.finalizer_cleanup_receipts = vec!["cleanup-receipt".to_string()];
    }
    if !has_authority {
        input.deletion_authority_refs.clear();
    }
    let decision = evaluate_deletion_gate(&input).expect("bounded deletion gate");
    let is_clear = pin_count == 0 && hold_count == 0 && has_authority && has_cleanup;
    assert_eq!(decision.decision == "deletion-ready", is_clear);
    assert_eq!(decision.unresolved_blockers.is_empty(), is_clear);
}
