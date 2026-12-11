//! Restart decisions with named, bounded backoff profiles.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn profile(max_attempts: u64) -> BackoffProfile {
    BackoffProfile {
        name: "default".to_string(),
        initial_delay_ms: 100,
        max_delay_ms: 10000,
        multiplier: 2.0,
        max_attempts,
    }
}

fn liveness_failure() -> LifecycleProbe {
    LifecycleProbe {
        kind: ProbeKind::Liveness,
        success: false,
        observed_generation: 1,
        probe_evidence_ref: content_ref_from_bytes(b"liveness"),
        status_condition_ref: None,
        policy_refs: vec![],
    }
}

fn restart_input(prior_restart_attempts: u64, backoff_profile: Option<BackoffProfile>) -> RestartDecisionInput {
    RestartDecisionInput {
        entity_ref: content_ref_from_bytes(b"entity"),
        entity_kind: "service".to_string(),
        current_generation: 1,
        probe_results: vec![],
        prior_restart_attempts,
        backoff_profile,
        authority_refs: vec![content_ref_from_bytes(b"auth")],
        resource_budget_refs: vec![],
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn restart_with_budget_and_probe_passes() {
    let mut input = restart_input(0, Some(profile(5)));
    input.probe_results = vec![liveness_failure()];
    let decision = evaluate_restart_decision(&input).expect("restart");
    assert_eq!(decision.decision, "pass");
    assert_eq!(decision.attempt_number, 1);
    assert_eq!(decision.status_condition_refs, vec!["restarting".to_string()]);

    input.prior_restart_attempts = 2;
    assert_eq!(evaluate_restart_decision(&input).expect("third").attempt_number, 3);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn restart_budget_exhausted_denies() {
    let decision = evaluate_restart_decision(&restart_input(5, Some(profile(5)))).expect("restart");
    assert_eq!(decision.decision, "deny");
    assert_eq!(decision.attempt_number, 5);
    assert_eq!(decision.diagnostics, vec!["restart budget exhausted: 5 of 5 attempts".to_string()]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn restart_without_profile_denies() {
    let decision = evaluate_restart_decision(&restart_input(0, None)).expect("restart");
    assert_eq!(decision.decision, "deny");
    assert_eq!(decision.diagnostics, vec!["unnamed backoff profile — restart must use a named profile".to_string()]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn restart_denies_without_authority_or_liveness_evidence() {
    let mut unauthorized = restart_input(0, Some(profile(5)));
    unauthorized.authority_refs.clear();
    let decision = evaluate_restart_decision(&unauthorized).expect("unauthorized");
    assert_eq!(decision.diagnostics, vec!["missing restart authority evidence".to_string()]);

    let decision = evaluate_restart_decision(&restart_input(1, Some(profile(5)))).expect("no liveness");
    assert_eq!(decision.decision, "deny");
    assert_eq!(decision.diagnostics, vec!["restart requested without liveness probe evidence".to_string()]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn restart_inputs_fail_closed() {
    let mut no_generation = restart_input(0, Some(profile(5)));
    no_generation.current_generation = 0;
    assert_error_contains(
        evaluate_restart_decision(&no_generation).expect_err("generation"),
        "current generation must be at least 1",
    );
    assert_error_contains(
        evaluate_restart_decision(&restart_input(0, Some(profile(0)))).expect_err("zero attempts"),
        "backoff profile max_attempts must be at least 1",
    );
    assert_error_contains(
        evaluate_restart_decision(&restart_input(0, Some(profile(1_001)))).expect_err("too many attempts"),
        "backoff profile max_attempts 1001 exceeds maximum 1000",
    );
    let mut unnamed = profile(5);
    unnamed.name.clear();
    assert_error_contains(
        evaluate_restart_decision(&restart_input(0, Some(unnamed))).expect_err("unnamed"),
        "backoff profile name must not be empty",
    );
    let mut no_ref = restart_input(0, Some(profile(5)));
    no_ref.entity_ref.clear();
    assert_error_contains(evaluate_restart_decision(&no_ref).expect_err("no ref"), "entity ref must not be empty");
    no_ref.entity_ref = "nope".to_string();
    assert_error_contains(
        evaluate_restart_decision(&no_ref).expect_err("bad ref"),
        "entity ref must be a valid content ref, got nope",
    );
}
