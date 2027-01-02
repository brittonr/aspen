//! Positive, negative, and Hegel property tests for bound `JoinToken`, durable two-phase nonce
//! consumption, unsigned Iroh ticket rejection, and Raft voter-promotion separation.
// r[verify molten.peer_bootstrap.single_step_cluster_join]

use crate::isolation::*;
use crate::onboarding::*;

const SECRET_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const ISSUER_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const NONCE_1: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NONCE_2: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn sample_bound_ledger() -> DurableNonceLedger {
    DurableNonceLedger::new(&DurableNonceLedgerConfig {
        audience: "aspen-prod",
        target_endpoint: "iroh:endpoint-bootstrap-01",
        wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("ledger")
}

struct BoundTokenSpec<'a> {
    token_id: &'a str,
    nonce: &'a str,
    config_epoch: u64,
    expires_at_epoch: u64,
}

fn sample_bound_token(spec: BoundTokenSpec<'_>) -> JoinToken {
    JoinToken::issue(&BoundJoinTokenIssueInput {
        token_id: spec.token_id,
        audience: "aspen-prod",
        target_endpoint: "iroh:endpoint-bootstrap-01",
        role: BootstrapJoinRole::Learner,
        config_epoch: spec.config_epoch,
        expires_at_epoch: spec.expires_at_epoch,
        nonce_blake3: spec.nonce,
        issuer_ref: ISSUER_REF,
        wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("issue bound token")
}

#[test]
fn two_phase_durable_nonce_blocks_concurrent_and_post_restart_replay() {
    let mut ledger = sample_bound_ledger();
    let token = sample_bound_token(BoundTokenSpec {
        token_id: "join-bound-1",
        nonce: NONCE_1,
        config_epoch: 7,
        expires_at_epoch: 1_000,
    });
    let wire = token.encode_wire();
    let decoded = JoinToken::decode_wire(&wire).expect("decode bound token");
    assert_eq!(decoded, token);

    let (reservation, persisted_reserved) = ledger
        .reserve_nonce(&decoded, &JoinRedemptionRequest {
            node_id: "node-4",
            expected_config_epoch: 7,
            now_epoch: 500,
        })
        .expect("reserve nonce");
    assert_eq!(persisted_reserved.disposition, NonceDisposition::Reserved);
    assert_eq!(ledger.nonce_disposition(NONCE_1), Some(NonceDisposition::Reserved));

    assert_eq!(
        ledger.reserve_nonce(&decoded, &JoinRedemptionRequest {
            node_id: "node-5",
            expected_config_epoch: 7,
            now_epoch: 500,
        }),
        Err(JoinTokenDenial::NonceAlreadyReserved)
    );

    let mut restarted_ledger = sample_bound_ledger();
    restarted_ledger.rehydrate_persisted_record(persisted_reserved).expect("rehydrate reserved nonce");
    assert_eq!(
        restarted_ledger.reserve_nonce(&decoded, &JoinRedemptionRequest {
            node_id: "node-4",
            expected_config_epoch: 7,
            now_epoch: 501,
        }),
        Err(JoinTokenDenial::NonceAlreadyReserved)
    );

    let (receipt, persisted_consumed) = ledger.commit_reserved_nonce(reservation, 502).expect("commit nonce");
    assert_eq!(receipt.node_id, "node-4");
    assert_eq!(receipt.admitted_role, BootstrapJoinRole::Learner);
    assert!(!receipt.is_voter_promotion_admitted);
    assert_eq!(persisted_consumed.disposition, NonceDisposition::Consumed);

    assert_eq!(
        ledger.reserve_nonce(&decoded, &JoinRedemptionRequest {
            node_id: "node-6",
            expected_config_epoch: 7,
            now_epoch: 503,
        }),
        Err(JoinTokenDenial::NonceReplay)
    );
}

#[test]
fn unsigned_iroh_tickets_and_voter_promotion_attempts_deny_fail_closed() {
    let endpoint_tickets = [
        "endpointaaac2a222222222222222222222222222222222222",
        "nodeaaac2a2222222222222222222222222222222222222222",
        "iroh-endpoint:abc123",
        r#"{"EndpointTicket":{"endpoint_addr":"node1"}}"#,
    ];
    for raw in endpoint_tickets {
        assert_eq!(
            reject_unsigned_iroh_ticket(raw),
            Err(JoinTokenDenial::UnsignedRoutingTicketRejected {
                ticket_kind: "iroh_tickets::endpoint::EndpointTicket",
            })
        );
        assert!(matches!(JoinToken::decode_wire(raw), Err(JoinTokenDenial::UnsignedRoutingTicketRejected { .. })));
    }

    let blob_tickets = [
        "blobaaac2a2222222222222222222222222222222222222222",
        "iroh-blob:deadbeef",
        r#"{"BlobTicket":{"hash_and_format":"blake3:deadbeef"}}"#,
    ];
    for raw in blob_tickets {
        assert_eq!(
            reject_unsigned_iroh_ticket(raw),
            Err(JoinTokenDenial::UnsignedRoutingTicketRejected {
                ticket_kind: "iroh_blobs::ticket::BlobTicket",
            })
        );
        assert!(matches!(JoinToken::decode_wire(raw), Err(JoinTokenDenial::UnsignedRoutingTicketRejected { .. })));
    }

    for voter_role in [
        "voter",
        "raft-voter",
        "raft_voter",
        "raft-promoter",
        "promoter",
        "consensus-voter",
    ] {
        assert_eq!(BootstrapJoinRole::parse(voter_role), Err(JoinTokenDenial::VoterPromotionForbidden));
    }

    let valid = sample_bound_token(BoundTokenSpec {
        token_id: "join-voter-test",
        nonce: NONCE_2,
        config_epoch: 7,
        expires_at_epoch: 1_000,
    });
    assert_eq!(valid.refuse_voter_promotion(), JoinTokenDenial::VoterPromotionForbidden);
    let tampered_wire = valid.encode_wire().replace("|learner|", "|voter|");
    assert_eq!(JoinToken::decode_wire(&tampered_wire), Err(JoinTokenDenial::VoterPromotionForbidden));
}

#[test]
fn bound_join_rejects_wrong_audience_endpoint_epoch_domain_and_expiry() {
    let mut ledger = sample_bound_ledger();
    let req = JoinRedemptionRequest {
        node_id: "node-4",
        expected_config_epoch: 7,
        now_epoch: 500,
    };

    let wrong_audience = JoinToken::issue(&BoundJoinTokenIssueInput {
        token_id: "join-wrong-aud",
        audience: "aspen-other",
        target_endpoint: "iroh:endpoint-bootstrap-01",
        role: BootstrapJoinRole::Learner,
        config_epoch: 7,
        expires_at_epoch: 1_000,
        nonce_blake3: NONCE_2,
        issuer_ref: ISSUER_REF,
        wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("token");
    assert_eq!(ledger.reserve_nonce(&wrong_audience, &req), Err(JoinTokenDenial::AudienceMismatch));

    let wrong_endpoint = JoinToken::issue(&BoundJoinTokenIssueInput {
        token_id: "join-wrong-ep",
        audience: "aspen-prod",
        target_endpoint: "iroh:endpoint-wrong-99",
        role: BootstrapJoinRole::Learner,
        config_epoch: 7,
        expires_at_epoch: 1_000,
        nonce_blake3: NONCE_2,
        issuer_ref: ISSUER_REF,
        wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("token");
    assert_eq!(ledger.reserve_nonce(&wrong_endpoint, &req), Err(JoinTokenDenial::TargetEndpointMismatch));

    let wrong_epoch = sample_bound_token(BoundTokenSpec {
        token_id: "join-wrong-epoch",
        nonce: NONCE_2,
        config_epoch: 6,
        expires_at_epoch: 1_000,
    });
    assert_eq!(
        ledger.reserve_nonce(&wrong_epoch, &req),
        Err(JoinTokenDenial::ConfigEpochMismatch {
            expected_epoch: 7,
            actual_epoch: 6,
        })
    );

    let dev_domain_token = JoinToken::issue(&BoundJoinTokenIssueInput {
        token_id: "join-dev-domain",
        audience: "aspen-prod",
        target_endpoint: "iroh:endpoint-bootstrap-01",
        role: BootstrapJoinRole::Learner,
        config_epoch: 7,
        expires_at_epoch: 1_000,
        nonce_blake3: NONCE_2,
        issuer_ref: ISSUER_REF,
        wire_domain: DEV_TRUST_WIRE_DOMAIN,
        cluster_secret_ref: SECRET_REF,
    })
    .expect("dev domain token");
    assert_eq!(ledger.reserve_nonce(&dev_domain_token, &req), Err(JoinTokenDenial::WireDomainMismatch));

    let expired = sample_bound_token(BoundTokenSpec {
        token_id: "join-expired",
        nonce: NONCE_2,
        config_epoch: 7,
        expires_at_epoch: 500,
    });
    assert_eq!(
        ledger.reserve_nonce(&expired, &req),
        Err(JoinTokenDenial::TokenExpired {
            expired_at_epoch: 500,
            now_epoch: 500,
        })
    );
}

#[hegel::test(test_cases = 32)]
fn durable_nonce_allows_at_most_one_reservation_and_never_grants_voter(tc: hegel::TestCase) {
    let config_epoch = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(10_000));
    let expires_at_epoch = tc.draw(hegel::generators::integers::<u64>().min_value(10).max_value(10_000));
    let now_epoch = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(10_000));
    let mut ledger = sample_bound_ledger();
    let token = sample_bound_token(BoundTokenSpec {
        token_id: "join-prop",
        nonce: NONCE_1,
        config_epoch,
        expires_at_epoch,
    });
    let req = JoinRedemptionRequest {
        node_id: "node-prop",
        expected_config_epoch: config_epoch,
        now_epoch,
    };

    let first = ledger.reserve_nonce(&token, &req);
    if now_epoch >= expires_at_epoch {
        assert_eq!(
            first,
            Err(JoinTokenDenial::TokenExpired {
                expired_at_epoch: expires_at_epoch,
                now_epoch,
            })
        );
    } else {
        let (reservation, _) = first.expect("first reservation succeeds");
        assert!(ledger.reserve_nonce(&token, &req).is_err());
        let (receipt, _) = ledger.commit_reserved_nonce(reservation, now_epoch).expect("commit");
        assert!(!receipt.is_voter_promotion_admitted);
        assert!(ledger.reserve_nonce(&token, &req).is_err());
    }
}
