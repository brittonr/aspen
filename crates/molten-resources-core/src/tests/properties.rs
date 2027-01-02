//! Bounded Hegel properties for the budget, admission-chain, runtime-limit, placement quota,
//! status-isolation, and deletion-gate laws.

use super::support::*;
use crate::budgets::*;
use crate::grants::*;
use crate::intake::*;
use crate::records::*;
use crate::scheduling::*;

fn draw_small(tc: &hegel::TestCase, maximum: u64) -> u64 {
    tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(maximum))
}

fn draw_flag(tc: &hegel::TestCase) -> bool {
    tc.draw(hegel::generators::booleans())
}

fn sample_grant(amount: u64) -> molten_preserves_core::model::PackedValue {
    resource_grant_value(&ResourceGrantInput {
        subject_ref: ref_for("subject"),
        scope: "scope".to_string(),
        kind: KIND_TRACE_BYTES.to_string(),
        amount,
        rate: None,
        window: None,
        not_before: None,
        expires_at: None,
        parent_ref: None,
        revocation_refs: Vec::new(),
        policy_refs: vec![ref_for("policy")],
        evidence_refs: vec![ref_for("evidence")],
    })
    .expect("grant")
}

// Consumption passes exactly up to the granted amount and consumes nothing past it, and a full
// mailbox refuses with an explicit overflow instead of dropping the message.
#[hegel::test(test_cases = 16)]
fn hegel_budget_monotonicity_queue_bounds_and_no_silent_drop(tc: hegel::TestCase) {
    let amount = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(16));
    let request = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(20));
    let grant_value = sample_grant(amount);
    let decision = consume_resource(&ConsumeInput {
        grant_value: &grant_value,
        prior_consumptions: &[],
        amount: request,
        logical_time: 0,
        sequence: 0,
        is_revoked: false,
    })
    .expect("consume");
    let expected = if request <= amount {
        ("pass", request)
    } else {
        ("throttle", 0)
    };
    assert_eq!((decision.decision.as_str(), decision.consumed), expected);
    assert_eq!(decision.remaining, amount - decision.consumed);
    let max_slots = draw_small(&tc, 4);
    let queue: Vec<String> = (0..max_slots).map(|index| ref_for(&format!("queued-{index}"))).collect();
    let mailbox = apply_mailbox_backpressure(&queue, &ref_for("new-message"), max_slots).expect("mailbox");
    assert_eq!(mailbox.queue, queue);
    assert!(!mailbox.accepted);
    assert_eq!(mailbox.overflow, Some(ref_for("new-message")));
}

// A chain passes, with a commit plan, exactly when every required phase has evidence; the first
// denied phase is followed only by skips.
#[hegel::test(test_cases = 64)]
fn hegel_admission_chain_skips_every_phase_after_the_first_denial(tc: hegel::TestCase) {
    let mut present = [true; 5];
    present.iter_mut().for_each(|is_present| *is_present = draw_flag(&tc));
    let evidence = |is_present: bool, label: &str| {
        is_present.then(|| PhaseEvidence {
            evidence_refs: vec![ref_for(label)],
        })
    };
    let input = AdmissionChainInput {
        operation: ResourceOperation::Delete,
        resource_ref: ref_for("resource"),
        candidate_ref: ref_for("candidate"),
        envelope_decode_passed: evidence(present[0], "env"),
        schema_validation_passed: evidence(present[1], "schema"),
        authority_preflight_passed: evidence(present[2], "authority"),
        defaulting_evidence: None,
        mutation_evidence: None,
        final_validation_passed: evidence(present[3], "final"),
        policy_evidence_gates: if present[4] {
            vec![ref_for("policy")]
        } else {
            Vec::new()
        },
    };
    let result = evaluate_admission_chain(&input);
    let is_complete = present.iter().all(|is_present| *is_present);
    assert_eq!(result.pass, is_complete);
    assert_eq!(result.commit_plan_ref.is_some(), is_complete);
    assert_eq!(result.phase_results.len(), AdmissionPhase::all().len());
    let first_denial = result.phase_results.iter().position(|phase| phase.decision == PhaseDecision::Deny);
    assert_eq!(first_denial.is_some(), !is_complete);
    if let Some(index) = first_denial {
        assert!(result.phase_results[index + 1..].iter().all(|phase| phase.decision == PhaseDecision::Skip));
    }
}

// With widening allowed, a selected frame size is admitted exactly up to its compiled hard cap.
#[hegel::test(test_cases = 64)]
fn hegel_runtime_limits_deny_exactly_past_the_hard_cap(tc: hegel::TestCase) {
    let caps = default_runtime_limit_hard_caps();
    let frame_bytes = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(caps.frame_bytes + 16));
    let overrides = RuntimeLimitOverrides {
        frame_bytes: Some(frame_bytes),
        session_bytes: Some(caps.session_bytes),
        ..RuntimeLimitOverrides::default()
    };
    let admission = admit_runtime_limits(RuntimeLimitAdmissionInput {
        profile: &default_runtime_limit_profile(),
        hard_caps: &caps,
        overrides: &overrides,
        allow_widening_overrides: true,
    })
    .expect("limit admission");
    let is_within_cap = frame_bytes <= caps.frame_bytes;
    assert_eq!(admission.decision == "pass", is_within_cap);
    assert_eq!(admission.limits.frame_bytes, frame_bytes);
}

// Placement admits a request exactly when every dimension fits, and a pass reports the capacity
// left after the request; a denial consumes nothing.
#[hegel::test(test_cases = 64)]
fn hegel_placement_fit_is_the_quota_law(tc: hegel::TestCase) {
    let requested_cpu = draw_small(&tc, 64);
    let requested_memory = draw_small(&tc, 64);
    let available_cpu = draw_small(&tc, 64);
    let available_memory = draw_small(&tc, 64);
    let request = placement_request(
        amounts(CpuMem {
            cpu_millis: requested_cpu,
            memory_bytes: requested_memory,
        }),
        Some(capacity(CpuMem {
            cpu_millis: available_cpu,
            memory_bytes: available_memory,
        })),
    );
    let decision = evaluate_placement_fit(&request).expect("well-formed placement request");
    let is_fitting = requested_cpu <= available_cpu && requested_memory <= available_memory;
    if is_fitting {
        assert_eq!(decision.decision, "pass");
        assert_eq!(
            decision.quota_consumed,
            Some(amounts(CpuMem {
                cpu_millis: available_cpu - requested_cpu,
                memory_bytes: available_memory - requested_memory,
            }))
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
