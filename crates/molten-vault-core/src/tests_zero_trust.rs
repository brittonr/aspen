//! Unit tests for `2-of-4` hardware/physical threshold root custody, ephemeral hardware-attested
//! leases (`<= 15m`), and zero-network / zero-Raft Break-Glass Local Recovery.

use crate::AdmittedHardwareRecoveryKey;
use crate::BreakGlassLocalRecoveryMachine;
use crate::BreakGlassRecoveryPhase;
use crate::BreakGlassRecoveryProof;
use crate::BreakGlassRecoveryRequest;
use crate::BreakGlassRecoveryScope;
use crate::ClusterKek;
use crate::CustodyDomainSlot;
use crate::EphemeralVaultLeaseRequest;
use crate::FROST_CRYPTO_NON_CLAIMS;
use crate::FrostPartialSignatureSubmission;
use crate::FrostRootActionKind;
use crate::FrostRootQuorumRequest;
use crate::FrostSignatureVerifierPort;
use crate::HardwareAttestationEvidence;
use crate::HardwareAttestationRootKind;
use crate::HardwareConsoleMacInput;
use crate::MAX_EPHEMERAL_LEASE_TTL_SECS;
use crate::RootCustodyDomainPolicy;
use crate::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA;
use crate::SealedLocalRecoveryAnchor;
use crate::SecondaryApproverEnrollment;
use crate::compute_hardware_console_response_mac;
use crate::compute_kek_commitment;
use crate::reconstruct_root_kek_two_of_four;
use crate::split_root_kek_two_of_four;
use crate::validate_ephemeral_vault_lease_request;
use crate::verify_break_glass_audit_chain;
use crate::verify_frost_root_quorum;

const ACTION_DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const GROUP_COMMITMENT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const PROOF_HEX: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const AGG_SIG_HEX: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

struct TestFrostVerifier {
    accept: bool,
}

impl FrostSignatureVerifierPort for TestFrostVerifier {
    fn verify_and_aggregate(
        &self,
        _group_commitment_blake3: &str,
        _action_digest_blake3: &str,
        submissions: &[FrostPartialSignatureSubmission],
    ) -> core::result::Result<alloc::string::String, crate::SecretError> {
        if !self.accept || submissions.len() < 2 {
            return Err(crate::SecretError::Unauthorized(alloc::string::String::from(
                "FROST signature verification failed",
            )));
        }
        Ok(alloc::string::String::from(AGG_SIG_HEX))
    }
}

fn hw_attestation(root_kind: HardwareAttestationRootKind, now_ms: u64) -> HardwareAttestationEvidence {
    HardwareAttestationEvidence {
        root_kind,
        cohort_ref: alloc::string::String::from("prod-cohort-1"),
        request_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        attestation_proof_blake3: alloc::string::String::from(PROOF_HEX),
        attested_at_ms: now_ms.saturating_sub(5_000),
        is_hardware_verified: true,
    }
}

// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[test]
fn ephemeral_lease_policy_admits_within_15m_and_denies_standing_over_ttl_or_unattested() {
    let now_ms = 1_700_000_000_000;
    let valid = EphemeralVaultLeaseRequest {
        principal: alloc::string::String::from("aspen-agent"),
        requested_ttl_secs: MAX_EPHEMERAL_LEASE_TTL_SECS,
        is_standing_credential: false,
        request_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        hardware_attestation: Some(hw_attestation(HardwareAttestationRootKind::IphoneSecureEnclaveFaceId, now_ms)),
        now_ms,
    };
    assert!(validate_ephemeral_vault_lease_request(&valid).is_ok());

    let mut standing = valid.clone();
    standing.is_standing_credential = true;
    let err = validate_ephemeral_vault_lease_request(&standing).expect_err("standing credential must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("standing credentials")));

    let mut over_ttl = valid.clone();
    over_ttl.requested_ttl_secs = 901;
    let err = validate_ephemeral_vault_lease_request(&over_ttl).expect_err("over-15m TTL must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("900s")));

    let mut unattested = valid;
    unattested.hardware_attestation = None;
    let err = validate_ephemeral_vault_lease_request(&unattested).expect_err("missing attestation must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("hardware attestation")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn two_of_four_domain_kek_split_and_reconstruct_denies_one_share_duplicate_and_tamper() {
    let kek = ClusterKek::from_bytes([0x42; 32]);
    let entropy = [0x99; 32];
    let shares = split_root_kek_two_of_four(&kek, &entropy).expect("2-of-4 split succeeds");
    assert_eq!(shares.len(), 4);
    assert_eq!(shares[0].domain_slot, CustodyDomainSlot::IphoneSecureEnclaveFaceId);
    assert_eq!(shares[1].domain_slot, CustodyDomainSlot::MacProAppleSiliconSecureEnclave);
    assert_eq!(shares[2].domain_slot, CustodyDomainSlot::PhysicalFido2YubiKey);
    assert_eq!(shares[3].domain_slot, CustodyDomainSlot::OfflineMetalPaperRecoveryShard);
    assert!(alloc::format!("{:?}", shares[0]).contains("[REDACTED]"));

    let commitment_hex = crate::identity::encoding::encode_lower_hex(&compute_kek_commitment(kek.as_bytes()));

    // iPhone Secure Enclave (Shard 1) + Physical FIDO2/YubiKey (Shard 3) succeeds.
    let (recovered, receipt) =
        reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone(), shares[2].clone()], 1_700_000_000_000)
            .expect("2-of-4 reconstruction succeeds");
    assert_eq!(recovered.as_bytes(), kek.as_bytes());
    assert_eq!(receipt.participating_indices, alloc::vec![1, 3]);

    // 1-of-4 denies fail-closed.
    let err = reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone()], 1_700_000_000_000)
        .expect_err("1-of-4 must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("at least 2")));

    // Duplicate shard denies fail-closed.
    let err =
        reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone(), shares[0].clone()], 1_700_000_000_000)
            .expect_err("duplicate shard must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("duplicate custody domain")));

    // Tampered share byte denies fail-closed.
    let mut tampered = shares[3].clone();
    tampered.share.payload[0] ^= 0xFF;
    let err = reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[1].clone(), tampered], 1_700_000_000_000)
        .expect_err("tampered share must deny");
    assert!(matches!(err, crate::SecretError::Crypto(ref m) if m.contains("commitment")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn frost_root_quorum_enforces_iphone_primary_anchor_two_of_four_and_attestation() {
    let now_ms = 1_700_000_000_000;
    let secondary = alloc::vec![SecondaryApproverEnrollment {
        approver_id: alloc::string::String::from("pixel-fold-secondary"),
        root_kind: HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary,
        key_commitment_blake3: alloc::string::String::from(PROOF_HEX),
    }];
    let mut policy =
        RootCustodyDomainPolicy::canonical_two_of_four(alloc::string::String::from(GROUP_COMMITMENT), secondary)
            .expect("canonical policy validates");

    let iphone_share = FrostPartialSignatureSubmission {
        domain_slot: CustodyDomainSlot::IphoneSecureEnclaveFaceId,
        shard_index: 1,
        group_commitment_blake3: alloc::string::String::from(GROUP_COMMITMENT),
        action_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        partial_signature_bytes: alloc::vec![0x11; 32],
        hardware_attestation: Some(hw_attestation(HardwareAttestationRootKind::IphoneSecureEnclaveFaceId, now_ms)),
    };
    let offline_metal_share = FrostPartialSignatureSubmission {
        domain_slot: CustodyDomainSlot::OfflineMetalPaperRecoveryShard,
        shard_index: 4,
        group_commitment_blake3: alloc::string::String::from(GROUP_COMMITMENT),
        action_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        partial_signature_bytes: alloc::vec![0x44; 32],
        hardware_attestation: None,
    };

    let verifier = TestFrostVerifier { accept: true };
    let receipt = verify_frost_root_quorum(&policy, &verifier, &FrostRootQuorumRequest {
        action_kind: FrostRootActionKind::TrustAnchorAdmission,
        action_digest_blake3: ACTION_DIGEST,
        submissions: &[iphone_share.clone(), offline_metal_share.clone()],
        now_ms,
    })
    .expect("2-of-4 FROST quorum succeeds");
    assert_eq!(receipt.non_claims, FROST_CRYPTO_NON_CLAIMS);
    assert_eq!(receipt.participating_indices, alloc::vec![1, 4]);

    // Cross-domain attestation spoof (Android StrongBox claiming iPhone Shard 1) denies fail-closed.
    let mut spoofed_root_iphone = iphone_share.clone();
    spoofed_root_iphone.hardware_attestation =
        Some(hw_attestation(HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary, now_ms));
    let err = verify_frost_root_quorum(&policy, &verifier, &FrostRootQuorumRequest {
        action_kind: FrostRootActionKind::RootPolicyRotation,
        action_digest_blake3: ACTION_DIGEST,
        submissions: &[spoofed_root_iphone, offline_metal_share.clone()],
        now_ms,
    })
    .expect_err("cross-domain attestation spoof must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("does not match custody domain")));

    // Missing hardware attestation on interactive iPhone slot denies fail-closed.
    let mut unattested_iphone = iphone_share.clone();
    unattested_iphone.hardware_attestation = None;
    let err = verify_frost_root_quorum(&policy, &verifier, &FrostRootQuorumRequest {
        action_kind: FrostRootActionKind::RootPolicyRotation,
        action_digest_blake3: ACTION_DIGEST,
        submissions: &[unattested_iphone, offline_metal_share],
        now_ms,
    })
    .expect_err("missing hardware attestation must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("fresh hardware attestation")));

    // Secondary Android StrongBox cannot displace Shard 1 (iPhone Secure Enclave).
    policy.primary_pocket_anchor = CustodyDomainSlot::AndroidStrongBoxSecondary;
    let err = policy.validate().expect_err("displacing Shard 1 must deny");
    assert!(matches!(err, crate::SecretError::Validation(ref m) if m.contains("Shard 1")));
}

fn sample_recovery_anchor(kek: &ClusterKek, hw_key: &[u8; 32]) -> SealedLocalRecoveryAnchor {
    let commitment_hex = crate::identity::encoding::encode_lower_hex(&compute_kek_commitment(kek.as_bytes()));
    SealedLocalRecoveryAnchor {
        schema: alloc::string::String::from(SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA),
        node_id: alloc::string::String::from("node-01"),
        generation: 5,
        kek_commitment_blake3: commitment_hex,
        admitted_hardware_keys: alloc::vec![AdmittedHardwareRecoveryKey {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            verification_key_hex: crate::identity::encoding::encode_lower_hex(hw_key),
        }],
    }
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_local_recovery_machine_enforces_zero_network_ttl_and_non_delegable() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let shares = split_root_kek_two_of_four(&kek, &[0x31; 32]).expect("split");
    let mut machine = BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &[0xAB; 32])).expect("init");
    assert!(!machine.requires_network());
    assert!(!machine.requires_raft_quorum());

    let delegable_req = BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from("attempted-delegation"),
        requested_scopes: alloc::vec![BreakGlassRecoveryScope::Unseal],
        requested_ttl_secs: 300,
        is_delegation_requested: true,
        prev_audit_receipt_ref: None,
        now_ms: 1_700_000_000_000,
        proof: BreakGlassRecoveryProof::OfflineTwoOfFourShares {
            shares: alloc::vec![shares[1].clone(), shares[3].clone()],
        },
    };
    let err = machine.execute(&delegable_req).expect_err("delegation must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("non-delegable")));
    assert_eq!(machine.phase(), BreakGlassRecoveryPhase::Denied);

    let mut valid_req = delegable_req;
    valid_req.is_delegation_requested = false;
    let out = machine.execute(&valid_req).expect("offline recovery succeeds");
    assert_eq!(machine.phase(), BreakGlassRecoveryPhase::CapabilityMinted);
    assert!(!out.capability.is_delegable);
    assert!(!out.audit_receipt.requires_network);
    assert!(!out.audit_receipt.requires_raft_quorum);
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_hardware_console_rejects_bad_mac_and_chains_valid_audit_receipt() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let hw_key = [0xAB; 32];
    let shares = split_root_kek_two_of_four(&kek, &[0x31; 32]).expect("split");
    let mut machine = BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &hw_key)).expect("init");

    let out1 = machine
        .execute(&BreakGlassRecoveryRequest {
            actor: alloc::string::String::from("britton"),
            reason: alloc::string::String::from("offline-unseal"),
            requested_scopes: alloc::vec![BreakGlassRecoveryScope::Unseal],
            requested_ttl_secs: 300,
            is_delegation_requested: false,
            prev_audit_receipt_ref: None,
            now_ms: 1_700_000_000_000,
            proof: BreakGlassRecoveryProof::OfflineTwoOfFourShares {
                shares: alloc::vec![shares[1].clone(), shares[3].clone()],
            },
        })
        .expect("offline recovery succeeds");

    let challenge = [0xEE; 32];
    let bad_hw_req = BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from("bad-mac-console"),
        requested_scopes: alloc::vec![BreakGlassRecoveryScope::Repair],
        requested_ttl_secs: 300,
        is_delegation_requested: false,
        prev_audit_receipt_ref: Some(alloc::format!("blake3:{}", out1.audit_receipt.receipt_digest_blake3)),
        now_ms: 1_700_000_010_000,
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_blake3: crate::identity::encoding::encode_lower_hex(&challenge),
            response_mac_blake3: alloc::string::String::from(ACTION_DIGEST),
        },
    };
    let err = machine.execute(&bad_hw_req).expect_err("bad hardware console MAC must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("challenge-response")));

    let good_mac = compute_hardware_console_response_mac(&HardwareConsoleMacInput {
        verification_key_bytes: &hw_key,
        node_id: "node-01",
        generation: 5,
        key_id: "yubikey-console",
        local_console_tty: "/dev/ttyS0",
        challenge_nonce: &challenge,
    });
    let good_hw_req = BreakGlassRecoveryRequest {
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_blake3: crate::identity::encoding::encode_lower_hex(&challenge),
            response_mac_blake3: good_mac,
        },
        ..bad_hw_req
    };
    let out2 = machine.execute(&good_hw_req).expect("hardware console recovery succeeds");
    verify_break_glass_audit_chain(&[out1.audit_receipt, out2.audit_receipt]).expect("chain verifies");
}
