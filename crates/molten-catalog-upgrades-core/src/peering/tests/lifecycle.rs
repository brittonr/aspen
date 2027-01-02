//! Session state machine behavior moved from the shell's session tests.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use super::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CONNECT_TICK: u64 = 4;

#[test]
fn session_reaches_connected_with_required_evidence() {
    let bootstrap_ref = ref_for("bootstrap");
    let authority_ref = ref_for("authority");
    let prior = session(StateKind::Admitted, vec![bootstrap_ref.clone()], vec![authority_ref.clone()]);
    let mut input = transition(prior, EventKind::Connect, StateKind::Connected);
    input.required_bootstrap_ref = Some(bootstrap_ref);
    input.required_authority_ref = Some(authority_ref);
    let receipt = apply_transition(&input).expect("transition");
    assert_eq!((receipt.decision.as_str(), receipt.session.state), ("pass", StateKind::Connected));
}

#[test]
fn wrong_topic_and_missing_authority_deny() {
    let prior = session(StateKind::Admitted, vec![ref_for("bootstrap")], Vec::new());
    let mut input = transition(prior, EventKind::Connect, StateKind::Connected);
    input.observed_topic = "wrong-topic".to_string();
    input.required_authority_ref = Some(ref_for("authority"));
    let receipt = apply_transition(&input).expect("transition");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("wrong topic")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("missing authority")));
    assert_eq!(receipt.session.state, StateKind::Admitted);
}

#[test]
fn transition_table_denies_skips_and_quarantine_bypass() {
    let bootstrap_ref = ref_for("bootstrap");
    let prior = session(StateKind::Discovered, vec![bootstrap_ref.clone()], vec![ref_for("authority")]);
    let mut skip = transition(prior, EventKind::Connect, StateKind::Connected);
    skip.required_bootstrap_ref = Some(bootstrap_ref);
    skip.required_authority_ref = Some(ref_for("authority"));
    let skip = apply_transition(&skip).expect("skip denial");
    assert_eq!(skip.decision, "deny");
    assert!(skip.diagnostics.iter().any(|diagnostic| diagnostic.contains("reviewed table")));

    let quarantined = session(StateKind::Quarantined, Vec::new(), vec![ref_for("authority")]);
    let mut bypass = transition(quarantined, EventKind::Connect, StateKind::Connected);
    bypass.required_authority_ref = Some(ref_for("authority"));
    let bypass = apply_transition(&bypass).expect("quarantine bypass denial");
    assert_eq!(bypass.decision, "deny");
    assert!(bypass.diagnostics.iter().any(|diagnostic| diagnostic.contains("recovery")));
}

#[test]
fn transition_receipt_binds_state_event_and_guards() {
    let bootstrap_ref = ref_for("bootstrap");
    let prior = session(StateKind::Negotiated, vec![bootstrap_ref.clone()], Vec::new());
    let mut input = transition(prior, EventKind::Admit, StateKind::Admitted);
    input.required_bootstrap_ref = Some(bootstrap_ref.clone());
    let receipt = apply_transition(&input).expect("admission");
    assert!(contains_text(&receipt.value, "admit"));
    assert!(contains_text(&receipt.value, &bootstrap_ref));
    assert!(contains_text(&receipt.value, "reviewed-transition-table"));
    assert_eq!(receipt.receipt_ref, canonical_hash(&receipt.value));
}

#[test]
fn denial_preserves_prior_state_and_replaces_diagnostics() {
    let prior = session(StateKind::Connected, Vec::new(), Vec::new());
    let decision = transition_decision(&transition(prior.clone(), EventKind::Revoke, StateKind::Revoked))
        .expect("revocation denial");
    assert_eq!((decision.decision.as_str(), decision.next_state), ("deny", StateKind::Connected));
    assert_eq!(decision.diagnostics, vec!["revocation transition requires revocation evidence".to_string()]);
    assert_eq!(decision.before_state_ref, canonical_hash(&record_value(&prior)));
    assert_eq!(decision.after_state_ref, canonical_hash(&record_value(&decision.session)));
}

#[test]
fn quarantine_is_reachable_from_any_state_and_recovery_needs_evidence() {
    let prior = session(StateKind::Handshaking, Vec::new(), Vec::new());
    let quarantine =
        apply_transition(&transition(prior, EventKind::Quarantine, StateKind::Quarantined)).expect("quarantine");
    assert_eq!(quarantine.session.state, StateKind::Quarantined);
    let mut recover = transition(quarantine.session, EventKind::Recover, StateKind::Invited);
    recover.required_recovery_ref = Some(ref_for("recovery"));
    let recovered = apply_transition(&recover).expect("recovery");
    assert_eq!((recovered.decision.as_str(), recovered.session.state), ("pass", StateKind::Invited));
}

#[test]
fn malformed_guard_refs_and_session_refs_are_refused() {
    let prior = session(StateKind::Admitted, Vec::new(), Vec::new());
    let mut input = transition(prior, EventKind::Connect, StateKind::Connected);
    input.required_authority_ref = Some("authority".to_string());
    let error = apply_transition(&input).expect_err("guard ref");
    assert_eq!(error.to_string(), "content ref must start with blake3:, got authority");
    let error = record_as_authority_denial(SessionDenialRequest {
        session_ref: "session",
        operation: "publish",
    })
    .expect_err("session ref");
    assert_eq!(error.failure_text(), "invalid harness artifact: content ref must start with blake3:, got session");
}

#[test]
fn connected_state_is_not_authority() {
    let session_ref = ref_for("session");
    let receipt = record_as_authority_denial(SessionDenialRequest {
        session_ref: &session_ref,
        operation: "publish",
    })
    .expect("denial");
    assert_eq!((receipt.decision.as_str(), receipt.session.state), ("deny", StateKind::Quarantined));
    assert!(receipt.diagnostics[0].contains("not authority"));
}

fn transition(prior: Record, event: EventKind, target: StateKind) -> TransitionInput {
    TransitionInput {
        prior,
        event,
        target,
        observed_topic: "node-control".to_string(),
        at_tick: CONNECT_TICK,
        required_bootstrap_ref: None,
        required_authority_ref: None,
        required_recovery_ref: None,
        revocation_ref: None,
    }
}

fn session(state: StateKind, bootstrap_refs: Vec<String>, authority_refs: Vec<String>) -> Record {
    Record {
        peer_ref: ref_for("peer"),
        session_ref: ref_for("session"),
        topic: "node-control".to_string(),
        state,
        bootstrap_refs,
        capability_refs: Vec::new(),
        authority_refs,
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource")],
        diagnostics: Vec::new(),
    }
}
