//! Unit tests for the replicated vault state machine.

mod security;

use super::*;

fn test_kek(seed: u8) -> crate::policy::ClusterKek {
    crate::policy::ClusterKek::from_bytes([seed; 32])
}

fn test_acl() -> crate::policy::SecretAcl {
    let mut machines = alloc::collections::BTreeSet::new();
    machines.insert(alloc::string::String::from("aspen1"));
    let mut units = alloc::collections::BTreeSet::new();
    units.insert(alloc::string::String::from("aspen-node.service"));
    crate::policy::SecretAcl {
        allowed_machines: machines,
        allowed_units: units,
        max_lease_secs: 3_600,
        allow_offline_cache: false,
    }
}

fn test_envelope(id: &crate::identity::SecretId, version: u64, seed: u8) -> crate::policy::EnvelopeCiphertext {
    crate::crypto::seal_secret(crate::crypto::SealRequest {
        kek: &test_kek(0x42),
        id,
        version,
        plaintext: b"super-secret-value",
        now_ms: 1_700_000_000_000,
        entropy: crate::crypto::EnvelopeEntropy {
            dek: [seed; 32],
            nonce: [seed.wrapping_add(1); 12],
            dek_nonce: [seed.wrapping_add(2); 12],
        },
    })
    .expect("seal envelope")
}

#[test]
fn two_replicas_converge_identically_and_snapshot_restores_fail_closed() {
    let policy = ThresholdCustodyPolicy::two_of_four(["alice", "bob", "carol", "dave"]).expect("2-of-4 policy");
    let mut replica_a = VaultStateMachine::new(policy.clone()).expect("replica a");
    let mut replica_b = VaultStateMachine::new(policy).expect("replica b");

    let id = crate::identity::SecretId::parse("shared/postgres/password").expect("secret id");
    let env = test_envelope(&id, 1, 0x11);
    let commit_hex = crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(
        test_kek(0x42).as_bytes(),
    ));

    let commands = alloc::vec![
        (1, 1, VaultLogCommand::RegisterCustodianShare {
            custodian_id: alloc::string::String::from("alice"),
            share_index: 1,
            kek_epoch: 1,
            commitment_blake3: commit_hex.clone(),
            actor: alloc::string::String::from("ops"),
            now_ms: 1_000,
        }),
        (2, 1, VaultLogCommand::PutSecret {
            id: id.clone(),
            envelope: env,
            acl: test_acl(),
            actor: alloc::string::String::from("ops"),
            now_ms: 2_000,
        }),
        (3, 2, VaultLogCommand::RevokePrincipal {
            principal: alloc::string::String::from("uid:1001"),
            grant_id: None,
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("decommissioned"),
            now_ms: 3_000,
        }),
    ];

    for (idx, term, cmd) in commands {
        let out_a = replica_a.apply_committed(idx, term, cmd.clone()).expect("apply a");
        let out_b = replica_b.apply_committed(idx, term, cmd).expect("apply b");
        assert_eq!(out_a, out_b);
    }

    assert_eq!(replica_a, replica_b);
    assert_eq!(replica_a.canonical_digest_hex(), replica_b.canonical_digest_hex());
    assert_eq!(replica_a.last_applied_index(), 3);
    assert_eq!(replica_a.last_applied_term(), 2);

    // Stale term and duplicate log index fail closed without mutating state.
    let before = replica_a.clone();
    assert!(
        replica_a
            .apply_committed(4, 1, VaultLogCommand::RevokePrincipal {
                principal: alloc::string::String::from("uid:2000"),
                grant_id: None,
                actor: alloc::string::String::from("ops"),
                reason: alloc::string::String::from("stale term"),
                now_ms: 4_000,
            })
            .is_err()
    );
    assert!(
        replica_a
            .apply_committed(3, 2, VaultLogCommand::RevokePrincipal {
                principal: alloc::string::String::from("uid:2000"),
                grant_id: None,
                actor: alloc::string::String::from("ops"),
                reason: alloc::string::String::from("dup index"),
                now_ms: 4_000,
            })
            .is_err()
    );
    assert_eq!(replica_a, before);

    // Snapshot roundtrip succeeds; tampered digest fails closed.
    let snap = replica_a.snapshot();
    let restored = VaultStateMachine::restore(snap.clone()).expect("restore valid snapshot");
    assert_eq!(restored, replica_a);

    let mut tampered = snap;
    tampered.state_digest_blake3 =
        alloc::string::String::from("0000000000000000000000000000000000000000000000000000000000000000");
    assert!(VaultStateMachine::restore(tampered).is_err());
}
