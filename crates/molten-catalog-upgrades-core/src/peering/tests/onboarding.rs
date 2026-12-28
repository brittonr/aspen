//! Positive and negative tests for single-step `cluster join` peering bootstrap admission receipts.
// r[verify molten.peer_bootstrap.single_step_cluster_join]

use super::*;
use crate::peering::*;

fn valid_join_input() -> PeerJoinBootstrapInput {
    PeerJoinBootstrapInput {
        audience: String::from("aspen-prod"),
        expected_audience: String::from("aspen-prod"),
        target_endpoint: String::from("iroh:endpoint-bootstrap-01"),
        expected_endpoint: String::from("iroh:endpoint-bootstrap-01"),
        requested_role: String::from("learner"),
        config_epoch: 5,
        expected_config_epoch: 5,
        expires_at_epoch: 2_000,
        now_epoch: 1_000,
        nonce_ref: ref_for("join-nonce-1"),
        reserved_or_consumed_nonce_refs: Vec::new(),
        issuer_ref: ref_for("cluster-ca"),
        wire_token_prefix: String::from(PEER_JOIN_TOKEN_WIRE_PREFIX),
        credential_kind: PeerJoinCredentialKind::SignedJoinToken,
        is_signature_verified: true,
    }
}

#[test]
fn valid_bound_join_admits_learner_without_voter_promotion() {
    let receipt = admit_peer_join_bootstrap(&valid_join_input()).expect("admit join");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(receipt.admitted_role.as_deref(), Some("learner"));
    assert!(!receipt.is_voter_promotion_admitted);
    assert!(receipt.diagnostics.is_empty());
    assert!(contains_text(&receipt.value, "peer-learner-onboarding-only"));
    assert!(contains_text(&receipt.value, "false"));
}

#[test]
fn unsigned_iroh_tickets_and_transport_only_credentials_deny_fail_closed() {
    for (kind, needle) in [
        (PeerJoinCredentialKind::UnsignedEndpointTicket, "EndpointTicket"),
        (PeerJoinCredentialKind::UnsignedBlobTicket, "BlobTicket"),
        (PeerJoinCredentialKind::TransportIdentityOnly, "transport identity"),
    ] {
        let mut input = valid_join_input();
        input.credential_kind = kind;
        let receipt = admit_peer_join_bootstrap(&input).expect("receipt");
        assert_eq!(receipt.decision, "deny");
        assert_eq!(receipt.admitted_role, None);
        assert!(!receipt.is_voter_promotion_admitted);
        assert!(receipt.diagnostics.iter().any(|diag| diag.contains(needle)));
    }
}

#[test]
fn voter_promotion_nonce_replay_and_binding_mismatches_deny_fail_closed() {
    let mut voter_input = valid_join_input();
    voter_input.requested_role = String::from("raft-voter");
    let voter_receipt = admit_peer_join_bootstrap(&voter_input).expect("voter receipt");
    assert_eq!(voter_receipt.decision, "deny");
    assert!(!voter_receipt.is_voter_promotion_admitted);
    assert!(voter_receipt.diagnostics.iter().any(|d| d.contains("voter promotion")));

    let mut replay_input = valid_join_input();
    replay_input.reserved_or_consumed_nonce_refs.push(replay_input.nonce_ref.clone());
    let replay_receipt = admit_peer_join_bootstrap(&replay_input).expect("replay receipt");
    assert_eq!(replay_receipt.decision, "deny");
    assert!(replay_receipt.diagnostics.iter().any(|d| d.contains("nonce")));

    let mut wrong_audience = valid_join_input();
    wrong_audience.audience = String::from("aspen-other");
    assert_eq!(admit_peer_join_bootstrap(&wrong_audience).expect("receipt").decision, "deny");

    let mut wrong_endpoint = valid_join_input();
    wrong_endpoint.target_endpoint = String::from("iroh:endpoint-other");
    assert_eq!(admit_peer_join_bootstrap(&wrong_endpoint).expect("receipt").decision, "deny");

    let mut wrong_epoch = valid_join_input();
    wrong_epoch.config_epoch = 4;
    assert_eq!(admit_peer_join_bootstrap(&wrong_epoch).expect("receipt").decision, "deny");

    let mut expired = valid_join_input();
    expired.now_epoch = expired.expires_at_epoch;
    assert_eq!(admit_peer_join_bootstrap(&expired).expect("receipt").decision, "deny");
}
