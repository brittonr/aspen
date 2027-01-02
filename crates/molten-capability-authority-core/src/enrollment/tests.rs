//! Unit tests for single-use `ClusterJoinToken` issuance and redemption.

use super::*;

const SECRET_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const ISSUER_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const NONCE_1: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NONCE_2: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn join_token_redemption_rejects_replay_expiry_tampering_and_wrong_cluster() {
    let mut ledger = JoinTokenLedger::new(JoinTokenLedgerConfig {
        cluster_id: "aspen-prod",
        cluster_secret_ref: SECRET_REF,
    })
    .expect("ledger");
    let token = ClusterJoinToken::issue(&JoinTokenIssueInput {
        token_id: "join-001",
        cluster_id: "aspen-prod",
        role: JoinRole::Learner,
        expires_at_epoch: 100,
        nonce_blake3: NONCE_1,
        issuer_ref: ISSUER_REF,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("issue token");

    // Expired token fails closed (at or after expires_at_epoch).
    assert!(ledger.redeem(&token, "node-a", 100).is_err());
    assert!(ledger.redeem(&token, "node-a", 101).is_err());

    // Tampered role fails closed.
    let mut tampered_role = token.clone();
    tampered_role.role = JoinRole::Voter;
    assert!(ledger.redeem(&tampered_role, "node-a", 50).is_err());

    // Tampered digest fails closed.
    let mut tampered_digest = token.clone();
    tampered_digest.digest_blake3 = alloc::string::String::from(ISSUER_REF);
    assert!(ledger.redeem(&tampered_digest, "node-a", 50).is_err());

    // Wrong cluster fails closed.
    let wrong_cluster = ClusterJoinToken::issue(&JoinTokenIssueInput {
        token_id: "join-002",
        cluster_id: "aspen-staging",
        role: JoinRole::Voter,
        expires_at_epoch: 200,
        nonce_blake3: NONCE_2,
        issuer_ref: ISSUER_REF,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("wrong cluster token");
    assert!(ledger.redeem(&wrong_cluster, "node-a", 50).is_err());

    // First valid redemption succeeds.
    let receipt = ledger.redeem(&token, "node-a", 50).expect("valid redeem");
    assert_eq!(receipt.node_id, "node-a");
    assert_eq!(receipt.role, JoinRole::Learner);
    assert_eq!(ledger.redeemed_count(), 1);
    assert!(ledger.is_redeemed("join-001"));

    // Replay of the same token fails closed.
    assert!(ledger.redeem(&token, "node-b", 51).is_err());

    // Distinct token_id reusing the same nonce fails closed.
    let nonce_replay = ClusterJoinToken::issue(&JoinTokenIssueInput {
        token_id: "join-003",
        cluster_id: "aspen-prod",
        role: JoinRole::Worker,
        expires_at_epoch: 200,
        nonce_blake3: NONCE_1,
        issuer_ref: ISSUER_REF,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("nonce replay token");
    assert!(ledger.redeem(&nonce_replay, "node-c", 52).is_err());
}
