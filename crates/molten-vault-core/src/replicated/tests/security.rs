//! Authorization, revocation, threshold custody, and break-glass security tests.

use super::super::*;

struct RevealWindow {
    min_log_index: u64,
    expected_kek_epoch: u64,
    now_ms: u64,
}

fn sample_reveal_input<'a>(id: &'a crate::identity::SecretId, window: RevealWindow) -> RevealAuthorizationInput<'a> {
    RevealAuthorizationInput {
        id,
        principal: "uid:1000",
        machine: "aspen1",
        unit: "aspen-node.service",
        grant_id: None,
        capability_token: None,
        capability_key: None,
        min_log_index: Some(window.min_log_index),
        expected_kek_epoch: Some(window.expected_kek_epoch),
        now_ms: window.now_ms,
    }
}

fn assert_revoked_grant_emits_single_denied_event_and_tamper_fails(
    sm: &mut CatalogStateMachine,
    id: &crate::identity::SecretId,
    token: &str,
    cap_key: &crate::tokens::CapabilityAuthorityKey,
) {
    sm.apply_committed(RaftLogPosition { log_index: 2, term: 1 }, CatalogLogCommand::RevokePrincipal {
        principal: alloc::string::String::from("uid:1000"),
        grant_id: Some(alloc::string::String::from("grant-01")),
        actor: alloc::string::String::from("security"),
        reason: alloc::string::String::from("grant leaked"),
        now_ms: 6_000,
    })
    .expect("revoke grant");

    let audit_len_before = sm.catalog().audit_len();
    let mut input = sample_reveal_input(id, RevealWindow {
        min_log_index: 2,
        expected_kek_epoch: 1,
        now_ms: 7_000,
    });
    input.capability_token = Some(token);
    input.capability_key = Some(cap_key);
    assert!(sm.authorize_reveal(&input).is_err());

    let all_events = sm.catalog().audit_log(crate::policy::MAX_AUDIT_EVENTS);
    let audit_start = usize::try_from(audit_len_before).expect("audit length fits in usize");
    let new_events = &all_events[audit_start..];
    assert_eq!(new_events.len(), 1);
    assert!(matches!(
        new_events[0].outcome,
        crate::journal::SecretAuditOutcome::Denied { ref reason } if reason == "capability_grant_revoked"
    ));
    assert!(!new_events.iter().any(|ev| ev.outcome == crate::journal::SecretAuditOutcome::Allowed));

    let mut tampered_audit_snap = sm.snapshot();
    let mut encoded_snap = serde_json::to_value(&tampered_audit_snap).expect("snap json");
    let audit_arr = encoded_snap["state"]["catalog"]["audit"].as_array_mut().expect("audit array");
    let last_event = audit_arr.last_mut().expect("last audit event");
    assert_eq!(last_event["outcome"]["status"], "denied");
    last_event["outcome"] = serde_json::json!({ "status": "allowed" });
    tampered_audit_snap = serde_json::from_value(encoded_snap).expect("tampered snap");
    assert!(CatalogStateMachine::restore(tampered_audit_snap).is_err());
}

#[test]
fn authorize_reveal_rejects_revoked_principal_revoked_grant_and_stale_state() {
    let mut sm = CatalogStateMachine::with_default_policy();
    let id = crate::identity::SecretId::parse("shared/api/token").expect("id");
    let kek = super::test_kek(0x42);
    let cap_key = crate::tokens::CapabilityAuthorityKey::derive_from_kek(&kek);

    sm.apply_committed(RaftLogPosition { log_index: 1, term: 1 }, CatalogLogCommand::PutSecret {
        id: id.clone(),
        envelope: super::test_envelope(&id, 1, 0x22),
        acl: super::test_acl(),
        actor: alloc::string::String::from("ops"),
        now_ms: 1_000,
    })
    .expect("put secret");

    let token = crate::tokens::issue_capability_token(&cap_key, &crate::tokens::CapabilityClaims {
        token_id: alloc::string::String::from("grant-01"),
        machine: alloc::string::String::from("aspen1"),
        unit: alloc::string::String::from("aspen-node.service"),
        secret_id: id.clone(),
        expires_ms: 99_000,
    })
    .expect("issue token");

    let mut fresh = sample_reveal_input(&id, RevealWindow {
        min_log_index: 1,
        expected_kek_epoch: 1,
        now_ms: 5_000,
    });
    fresh.grant_id = Some("grant-01");
    fresh.capability_token = Some(&token);
    fresh.capability_key = Some(&cap_key);
    assert!(sm.authorize_reveal(&fresh).is_ok());

    assert!(
        sm.authorize_reveal(&sample_reveal_input(&id, RevealWindow {
            min_log_index: 5,
            expected_kek_epoch: 1,
            now_ms: 5_000,
        }))
        .is_err()
    );
    assert!(
        sm.authorize_reveal(&sample_reveal_input(&id, RevealWindow {
            min_log_index: 1,
            expected_kek_epoch: 2,
            now_ms: 5_000,
        }))
        .is_err()
    );

    assert_revoked_grant_emits_single_denied_event_and_tamper_fails(&mut sm, &id, &token, &cap_key);

    sm.apply_committed(RaftLogPosition { log_index: 3, term: 1 }, CatalogLogCommand::RevokePrincipal {
        principal: alloc::string::String::from("uid:1000"),
        grant_id: None,
        actor: alloc::string::String::from("security"),
        reason: alloc::string::String::from("host compromised"),
        now_ms: 8_000,
    })
    .expect("revoke principal");
    assert!(
        sm.authorize_reveal(&sample_reveal_input(&id, RevealWindow {
            min_log_index: 3,
            expected_kek_epoch: 1,
            now_ms: 9_000,
        }))
        .is_err()
    );
}

fn assert_invalid_custody_policies_and_quorums_fail_closed(
    policy: &ThresholdCustodyPolicy,
    shares: &[crate::threshold::KekShare],
) {
    let ab = alloc::vec![alloc::string::String::from("a"), alloc::string::String::from("b")];
    assert!(ThresholdCustodyPolicy::new(1, ab.clone()).is_err());
    assert!(ThresholdCustodyPolicy::new(3, ab).is_err());
    assert!(ThresholdCustodyPolicy::two_of_four(["alice", "bob", "alice", "dave"]).is_err());

    assert!(
        verify_and_build_break_glass_receipt(BreakGlassRequest {
            policy,
            custodian_shares: &[("alice", &shares[0])],
            actor: "ops",
            reason: "outage",
            now_ms: 10_000,
        })
        .is_err()
    );
    assert!(
        verify_and_build_break_glass_receipt(BreakGlassRequest {
            policy,
            custodian_shares: &[("alice", &shares[0]), ("alice", &shares[1])],
            actor: "ops",
            reason: "outage",
            now_ms: 10_000,
        })
        .is_err()
    );
    assert!(
        verify_and_build_break_glass_receipt(BreakGlassRequest {
            policy,
            custodian_shares: &[("alice", &shares[0]), ("bob", &shares[0])],
            actor: "ops",
            reason: "outage",
            now_ms: 10_000,
        })
        .is_err()
    );
}

#[test]
fn threshold_custody_rejects_invalid_and_duplicate_custodians_and_flags_kek_rotation_after_break_glass() {
    let policy = ThresholdCustodyPolicy::two_of_four(["alice", "bob", "carol", "dave"]).expect("policy");
    let kek = super::test_kek(0x77);
    let shares = crate::threshold::split_kek(
        kek.as_bytes(),
        crate::threshold::SplitScheme {
            threshold_k: 2,
            total_n: 4,
        },
        &[0x99_u8; 32],
    )
    .expect("split 2-of-4");

    assert_invalid_custody_policies_and_quorums_fail_closed(&policy, &shares);

    let (recovered, receipt) = verify_and_build_break_glass_receipt(BreakGlassRequest {
        policy: &policy,
        custodian_shares: &[("alice", &shares[0]), ("carol", &shares[2])],
        actor: "ops",
        reason: "quorum loss disaster recovery",
        now_ms: 10_000,
    })
    .expect("break-glass recovery");
    assert_eq!(recovered.as_bytes(), kek.as_bytes());
    assert!(receipt.mandatory_kek_rotation_required);

    let mut sm = CatalogStateMachine::new(policy).expect("state machine");
    sm.apply_committed(RaftLogPosition { log_index: 1, term: 1 }, CatalogLogCommand::RecordBreakGlass { receipt })
        .expect("record break-glass");
    assert!(sm.mandatory_kek_rotation_required());

    let same_commit =
        crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(kek.as_bytes()));
    assert!(
        sm.apply_committed(RaftLogPosition { log_index: 2, term: 1 }, CatalogLogCommand::RotateKek {
            new_kek_epoch: 2,
            new_kek_commitment_blake3: same_commit,
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("re-use old kek"),
            now_ms: 11_000,
        })
        .is_err()
    );
    assert!(sm.mandatory_kek_rotation_required());

    let fresh_commit = crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(
        super::test_kek(0x88).as_bytes(),
    ));
    let outcome = sm
        .apply_committed(RaftLogPosition { log_index: 2, term: 1 }, CatalogLogCommand::RotateKek {
            new_kek_epoch: 2,
            new_kek_commitment_blake3: fresh_commit,
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("post-break-glass fresh KEK rotation"),
            now_ms: 12_000,
        })
        .expect("fresh kek rotation");
    assert!(matches!(outcome, CatalogApplyOutcome::KekRotated {
        kek_epoch: 2,
        cleared_break_glass_flag: true,
        ..
    }));
    assert!(!sm.mandatory_kek_rotation_required());
    assert_eq!(sm.kek_epoch(), 2);
}
