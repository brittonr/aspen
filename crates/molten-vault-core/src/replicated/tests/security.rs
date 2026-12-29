//! Authorization, revocation, threshold custody, and break-glass security tests.

use super::super::*;
use super::test_acl;
use super::test_envelope;
use super::test_kek;

#[test]
fn authorize_reveal_rejects_revoked_principal_revoked_grant_and_stale_state() {
    let mut sm = VaultStateMachine::with_default_policy();
    let id = crate::identity::SecretId::parse("shared/api/token").expect("id");
    let kek = test_kek(0x42);
    let cap_key = crate::tokens::CapabilityAuthorityKey::derive_from_kek(&kek);

    sm.apply_committed(1, 1, VaultLogCommand::PutSecret {
        id: id.clone(),
        envelope: test_envelope(&id, 1, 0x22),
        acl: test_acl(),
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

    // Fresh reveal succeeds.
    assert!(
        sm.authorize_reveal(&RevealAuthorizationInput {
            id: &id,
            principal: "uid:1000",
            machine: "aspen1",
            unit: "aspen-node.service",
            grant_id: Some("grant-01"),
            capability_token: Some(&token),
            capability_key: Some(&cap_key),
            min_log_index: Some(1),
            expected_kek_epoch: Some(1),
            now_ms: 5_000,
        })
        .is_ok()
    );

    // Stale replica index fails closed.
    assert!(
        sm.authorize_reveal(&RevealAuthorizationInput {
            id: &id,
            principal: "uid:1000",
            machine: "aspen1",
            unit: "aspen-node.service",
            grant_id: None,
            capability_token: None,
            capability_key: None,
            min_log_index: Some(5),
            expected_kek_epoch: Some(1),
            now_ms: 5_000,
        })
        .is_err()
    );

    // Stale KEK epoch fails closed.
    assert!(
        sm.authorize_reveal(&RevealAuthorizationInput {
            id: &id,
            principal: "uid:1000",
            machine: "aspen1",
            unit: "aspen-node.service",
            grant_id: None,
            capability_token: None,
            capability_key: None,
            min_log_index: Some(1),
            expected_kek_epoch: Some(2),
            now_ms: 5_000,
        })
        .is_err()
    );

    // Revoke grant -> reveal with that capability token fails closed AND emits zero spurious
    // `Allowed` audit events.
    sm.apply_committed(2, 1, VaultLogCommand::RevokePrincipal {
        principal: alloc::string::String::from("uid:1000"),
        grant_id: Some(alloc::string::String::from("grant-01")),
        actor: alloc::string::String::from("security"),
        reason: alloc::string::String::from("grant leaked"),
        now_ms: 6_000,
    })
    .expect("revoke grant");

    let audit_len_before_revoked_cap = sm.catalog().audit_len();
    assert!(
        sm.authorize_reveal(&RevealAuthorizationInput {
            id: &id,
            principal: "uid:1000",
            machine: "aspen1",
            unit: "aspen-node.service",
            grant_id: None,
            capability_token: Some(&token),
            capability_key: Some(&cap_key),
            min_log_index: Some(2),
            expected_kek_epoch: Some(1),
            now_ms: 7_000,
        })
        .is_err()
    );
    let all_events = sm.catalog().audit_log(crate::policy::MAX_AUDIT_EVENTS);
    let audit_start = usize::try_from(audit_len_before_revoked_cap).expect("audit length fits in usize");
    let new_events = &all_events[audit_start..];
    assert_eq!(new_events.len(), 1);
    assert!(matches!(
        new_events[0].outcome,
        crate::journal::SecretAuditOutcome::Denied { ref reason } if reason == "capability_grant_revoked"
    ));
    assert!(!new_events.iter().any(|ev| ev.outcome == crate::journal::SecretAuditOutcome::Allowed));

    // Mutating a Denied audit outcome to Allowed inside a VaultSnapshot must fail restore()
    // with digest mismatch!
    let mut tampered_audit_snap = sm.snapshot();
    let mut encoded_snap = serde_json::to_value(&tampered_audit_snap).expect("snap json");
    let audit_arr = encoded_snap["state"]["catalog"]["audit"].as_array_mut().expect("audit array");
    let last_event = audit_arr.last_mut().expect("last audit event");
    assert_eq!(last_event["outcome"]["status"], "denied");
    last_event["outcome"] = serde_json::json!({ "status": "allowed" });
    tampered_audit_snap = serde_json::from_value(encoded_snap).expect("tampered snap");
    assert!(VaultStateMachine::restore(tampered_audit_snap).is_err());

    // Revoke principal -> all reveals for principal fail closed.
    sm.apply_committed(3, 1, VaultLogCommand::RevokePrincipal {
        principal: alloc::string::String::from("uid:1000"),
        grant_id: None,
        actor: alloc::string::String::from("security"),
        reason: alloc::string::String::from("host compromised"),
        now_ms: 8_000,
    })
    .expect("revoke principal");

    assert!(
        sm.authorize_reveal(&RevealAuthorizationInput {
            id: &id,
            principal: "uid:1000",
            machine: "aspen1",
            unit: "aspen-node.service",
            grant_id: None,
            capability_token: None,
            capability_key: None,
            min_log_index: Some(3),
            expected_kek_epoch: Some(1),
            now_ms: 9_000,
        })
        .is_err()
    );
}

#[test]
fn threshold_custody_rejects_invalid_and_duplicate_custodians_and_flags_kek_rotation_after_break_glass() {
    // Reject threshold < 2, threshold > n, duplicate custodian.
    assert!(
        ThresholdCustodyPolicy::new(
            1,
            alloc::vec![alloc::string::String::from("a"), alloc::string::String::from("b"),]
        )
        .is_err()
    );
    assert!(
        ThresholdCustodyPolicy::new(
            3,
            alloc::vec![alloc::string::String::from("a"), alloc::string::String::from("b"),]
        )
        .is_err()
    );
    assert!(ThresholdCustodyPolicy::two_of_four(["alice", "bob", "alice", "dave"]).is_err());

    let policy = ThresholdCustodyPolicy::two_of_four(["alice", "bob", "carol", "dave"]).expect("policy");
    let kek = test_kek(0x77);
    let entropy = [0x99_u8; 32];
    let shares = crate::threshold::split_kek(kek.as_bytes(), 2, 4, &entropy).expect("split 2-of-4");

    // Fewer than threshold (< 2) fails closed.
    assert!(verify_and_build_break_glass_receipt(&policy, &[("alice", &shares[0])], "ops", "outage", 10_000).is_err());

    // Duplicate custodian fails closed.
    assert!(
        verify_and_build_break_glass_receipt(
            &policy,
            &[("alice", &shares[0]), ("alice", &shares[1])],
            "ops",
            "outage",
            10_000,
        )
        .is_err()
    );

    // Duplicate share index fails closed.
    assert!(
        verify_and_build_break_glass_receipt(
            &policy,
            &[("alice", &shares[0]), ("bob", &shares[0])],
            "ops",
            "outage",
            10_000,
        )
        .is_err()
    );

    // Valid 2-of-4 break-glass succeeds and flags mandatory KEK rotation.
    let (recovered, receipt) = verify_and_build_break_glass_receipt(
        &policy,
        &[("alice", &shares[0]), ("carol", &shares[2])],
        "ops",
        "quorum loss disaster recovery",
        10_000,
    )
    .expect("break-glass recovery");
    assert_eq!(recovered.as_bytes(), kek.as_bytes());
    assert!(receipt.mandatory_kek_rotation_required);

    let mut sm = VaultStateMachine::new(policy).expect("state machine");
    sm.apply_committed(1, 1, VaultLogCommand::RecordBreakGlass { receipt }).expect("record break-glass");
    assert!(sm.mandatory_kek_rotation_required());

    // Rotating to the SAME recovered KEK commitment is rejected!
    let same_commit =
        crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(kek.as_bytes()));
    assert!(
        sm.apply_committed(2, 1, VaultLogCommand::RotateKek {
            new_kek_epoch: 2,
            new_kek_commitment_blake3: same_commit,
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("re-use old kek"),
            now_ms: 11_000,
        },)
            .is_err()
    );
    assert!(sm.mandatory_kek_rotation_required());

    // Rotating to a FRESH KEK clears the mandatory rotation flag.
    let fresh_commit = crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(
        test_kek(0x88).as_bytes(),
    ));
    let outcome = sm
        .apply_committed(2, 1, VaultLogCommand::RotateKek {
            new_kek_epoch: 2,
            new_kek_commitment_blake3: fresh_commit,
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("post-break-glass fresh KEK rotation"),
            now_ms: 12_000,
        })
        .expect("fresh kek rotation");
    assert!(matches!(outcome, VaultApplyOutcome::KekRotated {
        kek_epoch: 2,
        cleared_break_glass_flag: true,
        ..
    }));
    assert!(!sm.mandatory_kek_rotation_required());
    assert_eq!(sm.kek_epoch(), 2);
}
