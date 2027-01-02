//! Peer profile, session, and transition receipt refs.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use crate::peering::tests::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const BOOTSTRAP: &str = "blake3:43b286c75abfd3ee0aad7e7aeb85a5caa03c78e7340ce6cdf4325e046fd49f4a";
const AUTHORITY: &str = "blake3:2ace05368f878531a55a3ed468a3c609b5fcd68a91197df5bc02e914e2656e09";

/// Receipt ref, decision, diagnostics, before and after state refs, and guard refs.
type TransitionPins<'a> = (&'a str, &'a str, &'a [&'a str], &'a str, &'a str, &'a [&'a str]);

#[test]
fn profile_and_session_values_match_the_shell() {
    let profile = Profile {
        peer_ref: ref_for("peer"),
        endpoint: "iroh:peer".to_string(),
        scope: "node-control".to_string(),
        resource_ref: ref_for("resource"),
        freshness_tick: 9,
        revocation_refs: vec![ref_for("revocation")],
        evidence_refs: vec![ref_for("evidence"), ref_for("evidence-2")],
    };
    assert_eq!(
        canonical_hash(&profile_value(&profile)),
        "blake3:b180c3bbadd4f3a24afbcfc3a6dea86e575a87244a04faba5298c0989febdd3f"
    );
    assert_eq!(
        canonical_hash(&record_value(&session(StateKind::Admitted))),
        "blake3:5e92ec65144c3237f3aff2fe9986c81ced2f2dc510437796bd8570177ffc8909"
    );
}

#[test]
fn connect_and_wrong_topic_transitions_match_the_shell() {
    let connect = transition(session(StateKind::Admitted), EventKind::Connect, StateKind::Connected, "node-control");
    assert_transition(
        &connect,
        (
            "blake3:561025d09e497449ddbf86ec32dc251a5782c9849b493133f36b6bfe5ffed840",
            "pass",
            &[],
            "blake3:5e92ec65144c3237f3aff2fe9986c81ced2f2dc510437796bd8570177ffc8909",
            "blake3:763c1e4f6d08e55c3115522f275b72e68f5c76e6ec25c8c3157c7f54796d9d3d",
            &[BOOTSTRAP, AUTHORITY],
        ),
    );
    let wrong = transition(session(StateKind::Quarantined), EventKind::Connect, StateKind::Connected, "other");
    assert_transition(
        &wrong,
        (
            "blake3:bc92ee333af02814c74384b9a980783673c082f86d03312964181cc277df1823",
            "deny",
            &[
                "wrong topic for peer session",
                "peer session transition is not in reviewed table",
                "terminal or quarantined peer session requires recovery transition",
            ],
            "blake3:8d96752cced45ece342b7472ad0e56e33d08e72d53e97c44ec82053770ba50fe",
            "blake3:0ebfb5fcd12ebe6dd990efd1812122c646390db1261dd40f012c15faaea08fd3",
            &[BOOTSTRAP, AUTHORITY],
        ),
    );
}

#[test]
fn revoke_transition_matches_the_shell() {
    let mut revoke = transition(session(StateKind::Connected), EventKind::Revoke, StateKind::Revoked, "node-control");
    revoke.revocation_ref = Some(ref_for("revocation"));
    revoke.required_recovery_ref = Some(ref_for("recovery"));
    assert_transition(
        &revoke,
        (
            "blake3:dc68960e103cc8adbab2c23ae409449e0bc768371b99e9097467f392869f54b6",
            "pass",
            &[],
            "blake3:852e708565b16d0a8a872fa6b4b71b93336f74870b72a4bcfbe916b8f72b8e3c",
            "blake3:3b488aeacceae50762db5222401a03b5de41e2c9b5052a88a16d882e21a22335",
            &[
                BOOTSTRAP,
                AUTHORITY,
                "blake3:be4033f0a91b3d46f4c407fb6d4fb2a939b92cc7eeecb7a3090d522ef84afaff",
                "blake3:c9fa38b49d0e95efd8363fbb9de5a8a7d25a0676dd2e5eb9aee6cd3363426239",
            ],
        ),
    );
}

#[test]
fn missing_evidence_transitions_match_the_shell() {
    let mut recover = transition(session(StateKind::Expired), EventKind::Recover, StateKind::Invited, "node-control");
    recover.at_tick = 0;
    recover.required_authority_ref = None;
    assert_transition(
        &recover,
        (
            "blake3:a28e97da21349be683583703377257762cd5255ab0787345e640a8d48293937f",
            "deny",
            &["recovery transition requires recovery evidence"],
            "blake3:6bf1fab85d00ef90dfa5197513de7dbaec85134850352520b2b199bcd798f742",
            "blake3:20cddeb9f88ebe1f1701ea53204577ef9fc385b59effb5324569b177806cdc76",
            &[BOOTSTRAP],
        ),
    );
    let mut admit = transition(session(StateKind::Negotiated), EventKind::Admit, StateKind::Admitted, "node-control");
    admit.required_bootstrap_ref = Some(ref_for("other-bootstrap"));
    assert_transition(
        &admit,
        (
            "blake3:50a81bea5b26a3a52ce1a05595d47fc603b526212db5618ec24fd2a960373564",
            "deny",
            &["missing bootstrap admission"],
            "blake3:2d392bcc930435ef1bf67e9875dd9b7004155473ae046e3487b1e7d9065fc863",
            "blake3:f32aca2ff2a5d6ac8856dc8e606c76464c2dc9e6d2dc4f702aa4f6e32da51e6b",
            &[
                "blake3:28246609f7e736a1d5d5a2599c11261ea8a2ec169ed93b0eeebfd0e857ec5ec7",
                AUTHORITY,
            ],
        ),
    );
}

#[test]
fn session_authority_denials_match_the_shell() {
    let session_ref = ref_for("session");
    let denial = record_as_authority_denial(SessionDenialRequest {
        session_ref: &session_ref,
        operation: "publish",
    })
    .expect("denial");
    assert_eq!(
        (denial.receipt_ref.as_str(), canonical_hash(&denial.value)),
        (
            "blake3:0b81643512b340d7397dee91a5dc44a6956f32dffe41e143d6f15879fd8970fc",
            "blake3:0b81643512b340d7397dee91a5dc44a6956f32dffe41e143d6f15879fd8970fc".to_string(),
        )
    );
    let error = record_as_authority_denial(SessionDenialRequest {
        session_ref: "blake3:00",
        operation: "publish",
    })
    .expect_err("short ref");
    assert_eq!(
        error.failure_text(),
        "invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:00"
    );
    let mut bad_guard =
        transition(session(StateKind::Admitted), EventKind::Connect, StateKind::Connected, "node-control");
    bad_guard.required_recovery_ref = Some("nope".to_string());
    let error = apply_transition(&bad_guard).expect_err("guard ref");
    assert_eq!(error.failure_text(), "invalid harness artifact: content ref must start with blake3:, got nope");
}

fn assert_transition(input: &TransitionInput, expected: TransitionPins<'_>) {
    let receipt = apply_transition(input).expect("transition");
    let decision = transition_decision(input).expect("decision");
    assert_eq!(canonical_hash(&receipt.value), receipt.receipt_ref);
    let actual = (
        receipt.receipt_ref.as_str(),
        receipt.decision.as_str(),
        receipt.diagnostics.iter().map(String::as_str).collect::<Vec<_>>(),
        decision.before_state_ref.as_str(),
        decision.after_state_ref.as_str(),
        decision.guard_refs.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let expected = (expected.0, expected.1, expected.2.to_vec(), expected.3, expected.4, expected.5.to_vec());
    assert_eq!(actual, expected);
}

fn session(state: StateKind) -> Record {
    Record {
        peer_ref: ref_for("peer"),
        session_ref: ref_for("session"),
        topic: "node-control".to_string(),
        state,
        bootstrap_refs: vec![ref_for("bootstrap")],
        capability_refs: vec![ref_for("capability")],
        authority_refs: vec![ref_for("authority")],
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource")],
        diagnostics: vec!["prior".to_string()],
    }
}

fn transition(prior: Record, event: EventKind, target: StateKind, topic: &str) -> TransitionInput {
    TransitionInput {
        prior,
        event,
        target,
        observed_topic: topic.to_string(),
        at_tick: 4,
        required_bootstrap_ref: Some(ref_for("bootstrap")),
        required_authority_ref: Some(ref_for("authority")),
        required_recovery_ref: None,
        revocation_ref: None,
    }
}
