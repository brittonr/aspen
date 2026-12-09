//! Canonical profile, session, and transition receipt values and the transition decision.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::gate::*;
use super::*;
use crate::failure::*;
use crate::peering::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn profile_value(profile: &Profile) -> PackedValue {
    record("peer-profile-v1", vec![
        string(PEER_PROFILE_SCHEMA),
        field("peer-ref", &profile.peer_ref),
        field("endpoint", &profile.endpoint),
        field("scope", &profile.scope),
        field("resource-ref", &profile.resource_ref),
        u64_field("freshness-tick", profile.freshness_tick),
        list_field("revocation-refs", &profile.revocation_refs),
        list_field("evidence-refs", &profile.evidence_refs),
    ])
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn record_value(session: &Record) -> PackedValue {
    record("peer-session-v1", vec![
        string(PEER_SESSION_SCHEMA),
        field("peer-ref", &session.peer_ref),
        field("session-ref", &session.session_ref),
        field("topic", &session.topic),
        field("state", session.state.as_str()),
        list_field("bootstrap-refs", &session.bootstrap_refs),
        list_field("capability-refs", &session.capability_refs),
        list_field("authority-refs", &session.authority_refs),
        list_field("policy-refs", &session.policy_refs),
        list_field("resource-refs", &session.resource_refs),
        list_field("diagnostics", &session.diagnostics),
    ])
}

/// Decides a session transition and binds the decision in its transition receipt.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn apply_transition(input: &TransitionInput) -> Result<TransitionReceipt> {
    let decision = transition_decision(input)?;
    let value = transition_decision_value(&decision);
    Ok(TransitionReceipt {
        receipt_ref: canonical_hash(&value),
        decision: decision.decision,
        session: decision.session,
        diagnostics: decision.diagnostics,
        value,
    })
}

/// Applies the reviewed transition table and guards; a denial keeps the prior state.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn transition_decision(input: &TransitionInput) -> Result<TransitionDecision> {
    let view = transition_view(input);
    let mut diagnostics = Vec::new();
    let mut guard_refs = Vec::new();
    collect_transition_guard_refs(view, &mut guard_refs)?;
    collect_transition_diagnostics(view, &mut diagnostics)?;
    let is_pass = diagnostics.is_empty();
    let next_state = if is_pass { input.target } else { input.prior.state };
    let mut session = input.prior.clone();
    session.state = next_state;
    session.diagnostics = diagnostics.clone();
    Ok(TransitionDecision {
        decision: if is_pass { "pass" } else { "deny" }.to_string(),
        prior_state: input.prior.state,
        event: input.event,
        target_state: input.target,
        next_state,
        before_state_ref: canonical_hash(&record_value(&input.prior)),
        after_state_ref: canonical_hash(&record_value(&session)),
        guard_refs,
        diagnostics,
        session,
    })
}

/// The denial that a peer session, being transport state, grants no authority for `operation`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn record_as_authority_denial(session_ref: &str, operation: &str) -> Result<TransitionReceipt> {
    validate_ref(session_ref)?;
    let diagnostics = vec![format!(
        "peer session {session_ref} is transport state, not authority for {operation}"
    )];
    let session = Record {
        peer_ref: session_ref.to_string(),
        session_ref: session_ref.to_string(),
        topic: operation.to_string(),
        state: StateKind::Quarantined,
        bootstrap_refs: Vec::new(),
        capability_refs: Vec::new(),
        authority_refs: Vec::new(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        diagnostics: diagnostics.clone(),
    };
    let value = transition_value("deny", &session, &diagnostics);
    Ok(TransitionReceipt {
        decision: "deny".to_string(),
        session,
        diagnostics,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

fn transition_decision_value(decision: &TransitionDecision) -> PackedValue {
    record("peer-session-transition-receipt-v1", vec![
        string(PEER_TRANSITION_SCHEMA),
        field("decision", &decision.decision),
        field("peer-ref", &decision.session.peer_ref),
        field("session-ref", &decision.session.session_ref),
        field("prior-state", decision.prior_state.as_str()),
        field("event", decision.event.as_str()),
        field("target-state", decision.target_state.as_str()),
        field("next-state", decision.next_state.as_str()),
        field("before-state", &decision.before_state_ref),
        field("after-or-preserved-state", &decision.after_state_ref),
        list_field("guard-refs", &decision.guard_refs),
        list_field("diagnostics", &decision.diagnostics),
        field("evidence-only", "transport-does-not-grant-authority"),
        checks_value(&[
            ("reviewed-transition-table", "pass"),
            ("deny-preserves-prior-state", "pass"),
            ("transport-not-authority", "pass"),
        ]),
    ])
}

fn transition_value(decision: &str, session: &Record, diagnostics: &[String]) -> PackedValue {
    record("peer-session-transition-receipt-v1", vec![
        string(PEER_TRANSITION_SCHEMA),
        field("decision", decision),
        field("peer-ref", &session.peer_ref),
        field("session-ref", &session.session_ref),
        field("state", session.state.as_str()),
        list_field("diagnostics", diagnostics),
        field("evidence-only", "transport-does-not-grant-authority"),
    ])
}
