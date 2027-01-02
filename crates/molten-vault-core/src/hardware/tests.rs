//! Unit tests for Silicon-to-Commit UKI + GF(256) threshold KEK unseal binding.

use super::*;

fn deterministic_entropy(seed: u8) -> crate::crypto::EnvelopeEntropy {
    crate::crypto::EnvelopeEntropy {
        dek: [seed.wrapping_add(11); 32],
        nonce: [seed.wrapping_add(22); 12],
        dek_nonce: [seed.wrapping_add(33); 12],
    }
}

fn uki_digest(label: &str) -> crate::uki_attest::ApprovedUkiHash {
    let digest = blake3::hash(label.as_bytes());
    let hex = crate::identity::encoding::encode_lower_hex(digest.as_bytes());
    crate::uki_attest::ApprovedUkiHash::parse(&hex).expect("valid approved uki hash")
}

fn sample_triad_envelopes(kek: &crate::policy::ClusterKek) -> alloc::vec::Vec<BoundSignerEnvelope> {
    let mantle = seal_bound_signer(SealBoundSignerInput {
        kek,
        signer_id: "mantle-quorum-builder",
        suite: SignerSuite::MantleEd25519Quorum {
            quorum_threshold: 2,
            quorum_total: 3,
        },
        secret_id: crate::identity::SecretId::parse("machine:aspen3/mantle/ed25519").expect("id"),
        version: 1,
        key_material: b"mantle-ed25519-quorum-seed-bytes-01",
        now_ms: 1_700_000_000_000,
        entropy: deterministic_entropy(1),
    })
    .expect("seal mantle");

    let noble = seal_bound_signer(SealBoundSignerInput {
        kek,
        signer_id: "noble-lms-hss-root",
        suite: SignerSuite::NobleLmsHss {
            tree_height: 10,
            winternitz_w: 4,
        },
        secret_id: crate::identity::SecretId::parse("machine:aspen3/noble/lms-hss").expect("id"),
        version: 1,
        key_material: b"noble-lms-hss-stateful-seed-bytes-02",
        now_ms: 1_700_000_000_000,
        entropy: deterministic_entropy(2),
    })
    .expect("seal noble");

    let ucan = seal_bound_signer(SealBoundSignerInput {
        kek,
        signer_id: "lattice-ucan-authority",
        suite: SignerSuite::LatticeUcan {
            audience_did: alloc::string::String::from("did:key:z6MkAspen3WorldAuthority"),
            capability_scope: alloc::string::String::from("aspen/world/promote"),
        },
        secret_id: crate::identity::SecretId::parse("machine:aspen3/lattice/ucan").expect("id"),
        version: 1,
        key_material: b"lattice-ucan-signing-key-bytes-03",
        now_ms: 1_700_000_000_000,
        entropy: deterministic_entropy(3),
    })
    .expect("seal ucan");

    let envelopes = alloc::vec![mantle, noble, ucan];
    debug_assert_eq!(envelopes.len(), 3);
    debug_assert!(envelopes.iter().all(|env| env.validate().is_ok()));
    envelopes
}

// r[verify aspen.w9.uki_threshold_vault]
#[test]
fn approved_uki_and_k_of_n_shares_unseal_mantle_noble_ucan_signers() {
    let kek_bytes = [0x5a_u8; 32];
    let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
    let split_entropy = [0x3c_u8; 64]; // 32 * (3 - 1) = 64 for 3-of-5
    let shares = crate::threshold::split_kek(
        &kek_bytes,
        crate::threshold::SplitScheme {
            threshold_k: 3,
            total_n: 5,
        },
        &split_entropy,
    )
    .expect("3-of-5 split");

    let approved_uki = uki_digest("onixos-aspen3-uki-gen-42");
    let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(crate::uki_attest::AttestationEnforcement::Required);
    policy.approve_machine_uki("aspen3", approved_uki.clone()).expect("approve uki");

    let envelopes = sample_triad_envelopes(&kek);
    let quorum_shares = alloc::vec![shares[0].clone(), shares[2].clone(), shares[4].clone()];

    let outcome = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
        policy: &policy,
        machine_id: "aspen3",
        uki_generation_id: 42,
        measured_uki_blake3: Some(approved_uki.as_str()),
        shares: &quorum_shares,
        envelopes: &envelopes,
    })
    .expect("approved UKI + 3-of-5 shares must unseal");

    assert_eq!(outcome.status, UkiThresholdStatus::UnsealedAttested);
    assert_eq!(outcome.receipt.status_line, UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
    assert!(outcome.receipt.has_complete_signer_triad());
    assert_eq!(outcome.unsealed_signers.len(), 3);
    assert_eq!(outcome.unsealed_signers[0].key_material.as_bytes(), b"mantle-ed25519-quorum-seed-bytes-01");
    assert_eq!(outcome.unsealed_signers[1].key_material.as_bytes(), b"noble-lms-hss-stateful-seed-bytes-02");
    assert_eq!(outcome.unsealed_signers[2].key_material.as_bytes(), b"lattice-ucan-signing-key-bytes-03");

    let dbg = alloc::format!("{:?}", outcome.unsealed_signers[0]);
    assert!(dbg.contains("[REDACTED]"));
    assert!(!dbg.contains("mantle-ed25519-quorum-seed"));

    verify_silicon_to_commit_receipt(&outcome.receipt).expect("valid receipt");
    let json = serde_json::to_string(&outcome.receipt).expect("serialize receipt");
    assert!(!json.contains("mantle-ed25519-quorum-seed"));
    let decoded: SiliconToCommitReceipt = serde_json::from_str(&json).expect("deserialize receipt");
    assert_eq!(decoded, outcome.receipt);
    verify_silicon_to_commit_receipt(&decoded).expect("decoded receipt verifies");
}

// r[verify aspen.w9.uki_threshold_vault]
#[test]
fn unapproved_uki_hash_fails_closed_even_with_valid_threshold_shares() {
    let kek_bytes = [0x77_u8; 32];
    let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
    let split_entropy = [0x19_u8; 32]; // 2-of-3
    let shares = crate::threshold::split_kek(
        &kek_bytes,
        crate::threshold::SplitScheme {
            threshold_k: 2,
            total_n: 3,
        },
        &split_entropy,
    )
    .expect("2-of-3 split");

    let approved_uki = uki_digest("onixos-aspen3-uki-approved");
    let rogue_uki = uki_digest("onixos-aspen3-uki-tampered-kernel");
    let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(crate::uki_attest::AttestationEnforcement::Required);
    policy.approve_machine_uki("aspen3", approved_uki).expect("approve uki");

    let envelopes = sample_triad_envelopes(&kek);

    let err = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
        policy: &policy,
        machine_id: "aspen3",
        uki_generation_id: 99,
        measured_uki_blake3: Some(rogue_uki.as_str()),
        shares: &shares[..2],
        envelopes: &envelopes,
    })
    .expect_err("unapproved UKI hash must fail closed");

    assert_eq!(err.status, UkiThresholdStatus::UnapprovedUkiRejected);
    assert_eq!(err.receipt.status, UkiThresholdStatus::UnapprovedUkiRejected);
    assert_ne!(err.receipt.status_line, UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
    assert!(err.receipt.signer_bindings.is_empty());
    assert!(matches!(err.uki_denial, Some(crate::uki_attest::UkiAttestationDenial::UnapprovedUkiHash { .. })));
    verify_silicon_to_commit_receipt(&err.receipt).expect("failure receipt is signed & valid");

    let permissive_policy =
        crate::uki_attest::ApprovedUkiPolicy::new(crate::uki_attest::AttestationEnforcement::Permissive);
    let unenrolled_err = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
        policy: &permissive_policy,
        machine_id: "rogue-host",
        uki_generation_id: 1,
        measured_uki_blake3: Some(rogue_uki.as_str()),
        shares: &shares[..2],
        envelopes: &envelopes,
    })
    .expect_err("unenrolled machine must fail closed");
    assert_eq!(unenrolled_err.status, UkiThresholdStatus::UnapprovedUkiRejected);
}

// r[verify aspen.w9.uki_threshold_vault]
#[test]
fn fewer_than_k_shamir_shares_fails_closed_even_with_approved_uki() {
    let kek_bytes = [0x88_u8; 32];
    let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
    let split_entropy = [0x44_u8; 64]; // 3-of-5
    let shares = crate::threshold::split_kek(
        &kek_bytes,
        crate::threshold::SplitScheme {
            threshold_k: 3,
            total_n: 5,
        },
        &split_entropy,
    )
    .expect("3-of-5 split");

    let approved_uki = uki_digest("onixos-aspen3-uki-approved");
    let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(crate::uki_attest::AttestationEnforcement::Required);
    policy.approve_machine_uki("aspen3", approved_uki.clone()).expect("approve uki");
    let envelopes = sample_triad_envelopes(&kek);

    let err_two = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
        policy: &policy,
        machine_id: "aspen3",
        uki_generation_id: 7,
        measured_uki_blake3: Some(approved_uki.as_str()),
        shares: &shares[..2],
        envelopes: &envelopes,
    })
    .expect_err("< k shares must fail closed");

    assert_eq!(err_two.status, UkiThresholdStatus::InsufficientThresholdShares);
    assert_eq!(err_two.receipt.status, UkiThresholdStatus::InsufficientThresholdShares);
    assert_ne!(err_two.receipt.status_line, UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
    assert!(matches!(
        err_two.threshold_error,
        Some(crate::threshold::ThresholdError::InsufficientShares {
            required: 3,
            provided: 2
        })
    ));
    assert!(err_two.receipt.signer_bindings.is_empty());

    let err_zero = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
        policy: &policy,
        machine_id: "aspen3",
        uki_generation_id: 7,
        measured_uki_blake3: Some(approved_uki.as_str()),
        shares: &[],
        envelopes: &envelopes,
    })
    .expect_err("0 shares must fail closed");
    assert_eq!(err_zero.status, UkiThresholdStatus::InsufficientThresholdShares);
}

#[test]
fn tampered_share_and_tampered_receipt_fail_closed() {
    let kek_bytes = [0xab_u8; 32];
    let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
    let split_entropy = [0x21_u8; 32];
    let mut shares = crate::threshold::split_kek(
        &kek_bytes,
        crate::threshold::SplitScheme {
            threshold_k: 2,
            total_n: 3,
        },
        &split_entropy,
    )
    .expect("2-of-3 split");

    let approved_uki = uki_digest("onixos-aspen3-uki-gen-10");
    let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(crate::uki_attest::AttestationEnforcement::Required);
    policy.approve_machine_uki("aspen3", approved_uki.clone()).expect("approve uki");
    let envelopes = sample_triad_envelopes(&kek);

    shares[1].payload[0] ^= 0x01;
    let err = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
        policy: &policy,
        machine_id: "aspen3",
        uki_generation_id: 10,
        measured_uki_blake3: Some(approved_uki.as_str()),
        shares: &shares[..2],
        envelopes: &envelopes,
    })
    .expect_err("corrupted share must fail closed");
    assert_eq!(err.status, UkiThresholdStatus::InsufficientThresholdShares);
    assert!(matches!(err.threshold_error, Some(crate::threshold::ThresholdError::CommitmentMismatch)));

    let mut tampered_receipt = *err.receipt;
    tampered_receipt.status = UkiThresholdStatus::UnsealedAttested;
    tampered_receipt.status_line = alloc::string::String::from(UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
    assert!(verify_silicon_to_commit_receipt(&tampered_receipt).is_err());
}
