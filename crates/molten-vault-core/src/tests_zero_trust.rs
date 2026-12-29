//! Unit tests for `2-of-4` hardware/physical threshold root custody, ephemeral hardware-attested
//! leases (`<= 15m`), and zero-network / zero-Raft Break-Glass Local Recovery.

use crate::AdmittedHardwareRecoveryKey;
use crate::BreakGlassLocalRecoveryMachine;
use crate::BreakGlassRecoveryPhase;
use crate::BreakGlassRecoveryPorts;
use crate::BreakGlassRecoveryProof;
use crate::BreakGlassRecoveryRequest;
use crate::BreakGlassRecoveryScope;
use crate::CapabilityAuthorityKey;
use crate::ClusterKek;
use crate::CustodyDomainSlot;
use crate::EphemeralVaultLeaseRequest;
use crate::FROST_CRYPTO_NON_CLAIMS;
use crate::FrostPartialSignatureSubmission;
use crate::FrostQuorumVerifierPorts;
use crate::FrostRootActionKind;
use crate::FrostRootQuorumRequest;
use crate::FrostSignatureVerifierPort;
use crate::HardwareAssertionVerifierPort;
use crate::HardwareAttestationEvidence;
use crate::HardwareAttestationRootKind;
use crate::HardwareAttestationVerifierPort;
use crate::HardwareConsoleAssertionInput;
use crate::IssueConsoleChallengeInput;
use crate::MAX_EPHEMERAL_LEASE_TTL_SECS;
use crate::RecoveryCapabilityKeyPort;
use crate::RootCustodyDomainPolicy;
use crate::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA;
use crate::SealedLocalRecoveryAnchor;
use crate::SecondaryApproverEnrollment;
use crate::UnwiredHardwareAttestationVerifier;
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

/// Explicit test-only asymmetric hardware attestation oracle (private secret distinct from public
/// payload; never exported in production).
struct TestHardwareAttestationOracle {
    is_hardware_backed: bool,
    device_secret: [u8; 32],
}

impl TestHardwareAttestationOracle {
    fn sign_payload(&self, root_kind: HardwareAttestationRootKind, request_digest: &str) -> alloc::vec::Vec<u8> {
        let mut h = blake3::Hasher::new_keyed(&self.device_secret);
        h.update(b"test-only-hw-attest-oracle\0");
        h.update(root_kind.as_str().as_bytes());
        h.update(request_digest.as_bytes());
        h.finalize().as_bytes().to_vec()
    }
}

impl HardwareAttestationVerifierPort for TestHardwareAttestationOracle {
    fn is_hardware_backed_verifier(&self) -> bool {
        self.is_hardware_backed
    }

    fn verify_hardware_evidence(
        &self,
        evidence: &HardwareAttestationEvidence,
        expected_request_digest_hex: &str,
    ) -> core::result::Result<(), crate::SecretError> {
        let expected = self.sign_payload(evidence.root_kind, expected_request_digest_hex);
        if evidence.attestation_payload_bytes == expected {
            Ok(())
        } else {
            Err(crate::SecretError::Unauthorized(alloc::string::String::from(
                "hardware attestation cryptographic verification failed",
            )))
        }
    }
}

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

/// Test-only asymmetric hardware console oracle: `public_key` is derived one-way from
/// `device_private_key`, so knowing `public_key` (stored in the anchor) cannot forge signatures.
struct TestHardwareConsoleOracle {
    is_asymmetric: bool,
    device_private_key: [u8; 32],
}

impl TestHardwareConsoleOracle {
    fn public_key(&self) -> [u8; 32] {
        blake3::derive_key("test-only-yubikey-public-key", &self.device_private_key)
    }

    fn sign_challenge(
        &self,
        node_id: &str,
        generation: u64,
        key_id: &str,
        tty: &str,
        nonce: &[u8; 32],
    ) -> alloc::vec::Vec<u8> {
        let mut h = blake3::Hasher::new_keyed(&self.device_private_key);
        h.update(b"test-only-yubikey-assertion\0");
        h.update(node_id.as_bytes());
        h.update(&generation.to_le_bytes());
        h.update(key_id.as_bytes());
        h.update(tty.as_bytes());
        h.update(nonce);
        h.finalize().as_bytes().to_vec()
    }
}

impl HardwareAssertionVerifierPort for TestHardwareConsoleOracle {
    fn is_asymmetric_hardware_verifier(&self) -> bool {
        self.is_asymmetric
    }

    fn verify_hardware_assertion(
        &self,
        input: &HardwareConsoleAssertionInput<'_>,
    ) -> core::result::Result<(), crate::SecretError> {
        if !crate::identity::encoding::ct_eq_bytes(input.public_key_bytes, &self.public_key()) {
            return Err(crate::SecretError::Unauthorized(alloc::string::String::from("hardware public key mismatch")));
        }
        let expected = self.sign_challenge(
            input.node_id,
            input.generation,
            input.key_id,
            input.local_console_tty,
            input.challenge_nonce,
        );
        if input.signature_bytes == expected.as_slice() {
            Ok(())
        } else {
            Err(crate::SecretError::Unauthorized(alloc::string::String::from(
                "asymmetric hardware console assertion verification failed",
            )))
        }
    }
}

struct TestTpmSealedKeyPort([u8; 32]);

impl RecoveryCapabilityKeyPort for TestTpmSealedKeyPort {
    fn unseal_local_recovery_signing_key(
        &self,
        _node_id: &str,
        _generation: u64,
    ) -> core::result::Result<CapabilityAuthorityKey, crate::SecretError> {
        Ok(CapabilityAuthorityKey::from_bytes(self.0))
    }
}

fn signed_hw_attestation(
    oracle: &TestHardwareAttestationOracle,
    root_kind: HardwareAttestationRootKind,
    now_ms: u64,
) -> HardwareAttestationEvidence {
    HardwareAttestationEvidence {
        root_kind,
        cohort_ref: alloc::string::String::from("prod-cohort-1"),
        request_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        attestation_payload_bytes: oracle.sign_payload(root_kind, ACTION_DIGEST),
        attested_at_ms: now_ms.saturating_sub(5_000),
    }
}

// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[test]
fn ephemeral_lease_policy_enforces_hardware_verifier_port_and_denies_unwired_or_self_asserted() {
    let now_ms = 1_700_000_000_000;
    let oracle = TestHardwareAttestationOracle {
        is_hardware_backed: true,
        device_secret: [0x55; 32],
    };
    let valid = EphemeralVaultLeaseRequest {
        principal: alloc::string::String::from("aspen-agent"),
        requested_ttl_secs: MAX_EPHEMERAL_LEASE_TTL_SECS,
        is_standing_credential: false,
        request_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        hardware_attestation: Some(signed_hw_attestation(
            &oracle,
            HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
            now_ms,
        )),
        now_ms,
    };

    // Unwired default verifier MUST deny fail-closed!
    let unwired_err = validate_ephemeral_vault_lease_request(&valid, &UnwiredHardwareAttestationVerifier)
        .expect_err("unwired verifier must deny fail-closed");
    assert!(matches!(unwired_err, crate::SecretError::Unauthorized(ref m) if m.contains("not hardware-backed")));

    // Self-asserted `is_hardware_verified` field in JSON MUST be rejected by
    // serde(deny_unknown_fields).
    let raw_forged_json = alloc::format!(
        r#"{{"root_kind":"iphone-secure-enclave-faceid","cohort_ref":"c1","request_digest_blake3":"{ACTION_DIGEST}","attestation_payload_bytes":[1,2,3],"attested_at_ms":1,"is_hardware_verified":true}}"#
    );
    assert!(serde_json::from_str::<HardwareAttestationEvidence>(&raw_forged_json).is_err());

    // Valid hardware-backed verifier mints non-constructible VerifiedHardwareAttestation witness.
    let witness = validate_ephemeral_vault_lease_request(&valid, &oracle).expect("valid hardware attestation admits");
    assert_eq!(witness.root_kind(), HardwareAttestationRootKind::IphoneSecureEnclaveFaceId);

    let mut standing = valid.clone();
    standing.is_standing_credential = true;
    let err = validate_ephemeral_vault_lease_request(&standing, &oracle).expect_err("standing credential must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("standing credentials")));

    let mut over_ttl = valid.clone();
    over_ttl.requested_ttl_secs = 901;
    let err = validate_ephemeral_vault_lease_request(&over_ttl, &oracle).expect_err("over-15m TTL must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("900s")));

    let mut forged_payload = valid;
    forged_payload.hardware_attestation = Some(HardwareAttestationEvidence {
        root_kind: HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
        cohort_ref: alloc::string::String::from("prod-cohort-1"),
        request_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        attestation_payload_bytes: alloc::vec![0xFF; 32],
        attested_at_ms: now_ms.saturating_sub(5_000),
    });
    let err = validate_ephemeral_vault_lease_request(&forged_payload, &oracle).expect_err("forged payload must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("cryptographic verification failed")));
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
    let (recovered, receipt) =
        reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone(), shares[2].clone()], 1_700_000_000_000)
            .expect("2-of-4 reconstruction succeeds");
    assert_eq!(recovered.as_bytes(), kek.as_bytes());
    assert_eq!(receipt.participating_indices, alloc::vec![1, 3]);

    let err = reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone()], 1_700_000_000_000)
        .expect_err("1-of-4 must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("at least 2")));

    let err =
        reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone(), shares[0].clone()], 1_700_000_000_000)
            .expect_err("duplicate shard must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("duplicate custody domain")));

    let mut tampered = shares[3].clone();
    tampered.share.payload[0] ^= 0xFF;
    let err = reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[1].clone(), tampered], 1_700_000_000_000)
        .expect_err("tampered share must deny");
    assert!(matches!(err, crate::SecretError::Crypto(ref m) if m.contains("commitment")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn frost_root_quorum_enforces_iphone_primary_anchor_two_of_four_and_verified_attestation() {
    let now_ms = 1_700_000_000_000;
    let att_oracle = TestHardwareAttestationOracle {
        is_hardware_backed: true,
        device_secret: [0x66; 32],
    };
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
        hardware_attestation: Some(signed_hw_attestation(
            &att_oracle,
            HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
            now_ms,
        )),
    };
    let offline_metal_share = FrostPartialSignatureSubmission {
        domain_slot: CustodyDomainSlot::OfflineMetalPaperRecoveryShard,
        shard_index: 4,
        group_commitment_blake3: alloc::string::String::from(GROUP_COMMITMENT),
        action_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        partial_signature_bytes: alloc::vec![0x44; 32],
        hardware_attestation: None,
    };

    let frost_verifier = TestFrostVerifier { accept: true };
    let unwired_ports = FrostQuorumVerifierPorts {
        frost_verifier: &frost_verifier,
        attestation_verifier: &UnwiredHardwareAttestationVerifier,
    };
    let err = verify_frost_root_quorum(&policy, &unwired_ports, &FrostRootQuorumRequest {
        action_kind: FrostRootActionKind::TrustAnchorAdmission,
        action_digest_blake3: ACTION_DIGEST,
        submissions: &[iphone_share.clone(), offline_metal_share.clone()],
        now_ms,
    })
    .expect_err("unwired attestation port must deny interactive FROST share");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("not hardware-backed")));

    let ports = FrostQuorumVerifierPorts {
        frost_verifier: &frost_verifier,
        attestation_verifier: &att_oracle,
    };
    let receipt = verify_frost_root_quorum(&policy, &ports, &FrostRootQuorumRequest {
        action_kind: FrostRootActionKind::TrustAnchorAdmission,
        action_digest_blake3: ACTION_DIGEST,
        submissions: &[iphone_share.clone(), offline_metal_share.clone()],
        now_ms,
    })
    .expect("2-of-4 FROST quorum succeeds");
    assert_eq!(receipt.non_claims, FROST_CRYPTO_NON_CLAIMS);
    assert_eq!(receipt.participating_indices, alloc::vec![1, 4]);

    let mut spoofed_root_iphone = iphone_share;
    spoofed_root_iphone.hardware_attestation = Some(signed_hw_attestation(
        &att_oracle,
        HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary,
        now_ms,
    ));
    let err = verify_frost_root_quorum(&policy, &ports, &FrostRootQuorumRequest {
        action_kind: FrostRootActionKind::RootPolicyRotation,
        action_digest_blake3: ACTION_DIGEST,
        submissions: &[spoofed_root_iphone, offline_metal_share],
        now_ms,
    })
    .expect_err("cross-domain attestation spoof must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("does not match custody domain")));

    policy.primary_pocket_anchor = CustodyDomainSlot::AndroidStrongBoxSecondary;
    let err = policy.validate().expect_err("displacing Shard 1 must deny");
    assert!(matches!(err, crate::SecretError::Validation(ref m) if m.contains("Shard 1")));
}

fn sample_recovery_anchor(kek: &ClusterKek, public_key: &[u8; 32]) -> SealedLocalRecoveryAnchor {
    let commitment_hex = crate::identity::encoding::encode_lower_hex(&compute_kek_commitment(kek.as_bytes()));
    SealedLocalRecoveryAnchor {
        schema: alloc::string::String::from(SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA),
        node_id: alloc::string::String::from("node-01"),
        generation: 5,
        kek_commitment_blake3: commitment_hex,
        admitted_hardware_keys: alloc::vec![AdmittedHardwareRecoveryKey {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            public_key_hex: crate::identity::encoding::encode_lower_hex(public_key),
        }],
    }
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_local_recovery_machine_enforces_zero_network_ttl_and_non_delegable() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let shares = split_root_kek_two_of_four(&kek, &[0x31; 32]).expect("split");
    let oracle = TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let mut machine =
        BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &oracle.public_key())).expect("init");
    assert!(!machine.requires_network());
    assert!(!machine.requires_raft_quorum());

    let unwired = BreakGlassRecoveryPorts::fail_closed_unwired();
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
    let err = machine.execute(&delegable_req, &unwired).expect_err("delegation must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("non-delegable")));
    assert_eq!(machine.phase(), BreakGlassRecoveryPhase::Denied);

    let mut valid_req = delegable_req;
    valid_req.is_delegation_requested = false;
    let out = machine.execute(&valid_req, &unwired).expect("offline 2-of-4 succeeds without hardware ports");
    assert_eq!(machine.phase(), BreakGlassRecoveryPhase::CapabilityMinted);
    assert!(!out.capability.is_delegable);
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_hardware_console_enforces_single_use_challenge_anti_replay_and_asymmetric_ports() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let oracle = TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let tpm_key_port = TestTpmSealedKeyPort([0x88; 32]);
    let ports = BreakGlassRecoveryPorts {
        hardware_assertion_verifier: &oracle,
        recovery_signing_key_port: &tpm_key_port,
    };
    let mut machine =
        BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &oracle.public_key())).expect("init");

    // 1. Caller-chosen challenge nonce (not issued by machine) MUST deny!
    let caller_nonce = [0xEE; 32];
    let caller_sig = oracle.sign_challenge("node-01", 5, "yubikey-console", "/dev/ttyS0", &caller_nonce);
    let caller_req = BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from("caller-chosen-nonce"),
        requested_scopes: alloc::vec![BreakGlassRecoveryScope::Repair],
        requested_ttl_secs: 300,
        is_delegation_requested: false,
        prev_audit_receipt_ref: None,
        now_ms: 1_700_000_010_000,
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_hex: crate::identity::encoding::encode_lower_hex(&caller_nonce),
            signature_bytes: caller_sig,
        },
    };
    let err = machine.execute(&caller_req, &ports).expect_err("caller-chosen nonce must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("not issued")));

    // 2. Machine-issued challenge fails closed under unwired verifier!
    let issued_nonce = [0xC1; 32];
    let challenge = machine
        .issue_console_challenge(&IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: issued_nonce,
            now_ms: 1_700_000_010_000,
            ttl_ms: 60_000,
        })
        .expect("challenge issues");
    let valid_sig = oracle.sign_challenge("node-01", 5, "yubikey-console", "/dev/ttyS0", &issued_nonce);
    let valid_hw_req = BreakGlassRecoveryRequest {
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_hex: challenge.nonce_hex,
            signature_bytes: valid_sig,
        },
        ..caller_req
    };
    let unwired_err = machine
        .execute(&valid_hw_req, &BreakGlassRecoveryPorts::fail_closed_unwired())
        .expect_err("unwired verifier must fail closed");
    assert!(matches!(unwired_err, crate::SecretError::Unauthorized(ref m) if m.contains("asymmetric")));

    // 3. Valid asymmetric hardware assertion succeeds once, then REPLAYING it MUST deny!
    let out = machine.execute(&valid_hw_req, &ports).expect("valid hardware assertion succeeds");
    verify_break_glass_audit_chain(&[out.audit_receipt]).expect("single receipt verifies");

    let replay_err = machine.execute(&valid_hw_req, &ports).expect_err("replayed assertion must deny");
    assert!(matches!(replay_err, crate::SecretError::Unauthorized(ref m) if m.contains("replay denied")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_hardware_console_rejects_expired_challenge() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let oracle = TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let tpm_key_port = TestTpmSealedKeyPort([0x88; 32]);
    let ports = BreakGlassRecoveryPorts {
        hardware_assertion_verifier: &oracle,
        recovery_signing_key_port: &tpm_key_port,
    };
    let mut machine =
        BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &oracle.public_key())).expect("init");

    let exp_nonce = [0xC2; 32];
    let exp_challenge = machine
        .issue_console_challenge(&IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: exp_nonce,
            now_ms: 1_700_000_010_000,
            ttl_ms: 5_000,
        })
        .expect("exp challenge issues");
    let exp_sig = oracle.sign_challenge("node-01", 5, "yubikey-console", "/dev/ttyS0", &exp_nonce);
    let exp_req = BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from("expired-console-challenge"),
        requested_scopes: alloc::vec![BreakGlassRecoveryScope::Repair],
        requested_ttl_secs: 300,
        is_delegation_requested: false,
        prev_audit_receipt_ref: None,
        now_ms: 1_700_000_020_000,
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_hex: exp_challenge.nonce_hex,
            signature_bytes: exp_sig,
        },
    };
    let exp_err = machine.execute(&exp_req, &ports).expect_err("expired challenge must deny");
    assert!(matches!(exp_err, crate::SecretError::Unauthorized(ref m) if m.contains("expired")));
}

fn nonce_for_index(idx: u64) -> [u8; 32] {
    let mut entropy = [0u8; 32];
    entropy[..8].copy_from_slice(&idx.to_le_bytes());
    entropy[31] = 0xA5;
    entropy
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_pending_challenge_spam_evicts_expired_entries_without_lockout() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let oracle = TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let mut machine =
        BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &oracle.public_key())).expect("init");
    let t0 = 1_700_000_000_000;
    let ttl_ms = 5_000;

    for i in 1..=crate::MAX_PENDING_CONSOLE_CHALLENGES {
        let _ = machine
            .issue_console_challenge(&IssueConsoleChallengeInput {
                key_id: "yubikey-console",
                local_console_tty: "/dev/ttyS0",
                entropy: nonce_for_index(i),
                now_ms: t0,
                ttl_ms,
            })
            .expect("slot within 64 pending cap succeeds");
    }
    assert_eq!(machine.pending_challenge_count(), 64);

    // 65th concurrent unexpired challenge MUST deny fail-closed.
    let overflow_err = machine
        .issue_console_challenge(&IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: nonce_for_index(999),
            now_ms: t0 + 1_000,
            ttl_ms,
        })
        .expect_err("exceeding 64 active pending challenges must deny");
    assert!(matches!(overflow_err, crate::SecretError::Unauthorized(ref m) if m.contains("limit exceeded")));

    // Once the 64 spammed challenges expire, issuing a new challenge evicts them (anti-lockout).
    let fresh = machine
        .issue_console_challenge(&IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: nonce_for_index(1_000),
            now_ms: t0 + ttl_ms,
            ttl_ms,
        })
        .expect("expired pending challenges must be evicted on issue");
    assert_eq!(machine.pending_challenge_count(), 1);
    assert_eq!(fresh.issued_at_ms, t0 + ttl_ms);
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_used_nonce_ledger_prunes_expired_entries_while_denying_unexpired_replay() {
    let kek = ClusterKek::from_bytes([0x7E; 32]);
    let oracle = TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let tpm_key_port = TestTpmSealedKeyPort([0x88; 32]);
    let ports = BreakGlassRecoveryPorts {
        hardware_assertion_verifier: &oracle,
        recovery_signing_key_port: &tpm_key_port,
    };
    let mut machine =
        BreakGlassLocalRecoveryMachine::new(sample_recovery_anchor(&kek, &oracle.public_key())).expect("init");

    let base_ms = 1_700_000_000_000;
    let ttl_ms = 5_000;

    // Consume MAX_USED_CONSOLE_NONCES (1,024) single-use challenges over advancing time on a
    // long-lived node: expired entries are pruned so the 1,025th recovery NEVER locks out!
    let mut last_challenge_nonce = [0u8; 32];
    let mut last_challenge_hex = alloc::string::String::new();
    let mut last_now_ms = base_ms;
    for i in 1..=(crate::MAX_USED_CONSOLE_NONCES + 5) {
        let now_ms = base_ms + (i * 10_000);
        let nonce = nonce_for_index(i);
        let challenge = machine
            .issue_console_challenge(&IssueConsoleChallengeInput {
                key_id: "yubikey-console",
                local_console_tty: "/dev/ttyS0",
                entropy: nonce,
                now_ms,
                ttl_ms,
            })
            .expect("long-lived node challenge must never lock out");
        let sig = oracle.sign_challenge("node-01", 5, "yubikey-console", "/dev/ttyS0", &nonce);
        let req = BreakGlassRecoveryRequest {
            actor: alloc::string::String::from("britton"),
            reason: alloc::string::String::from("long-lived-drill"),
            requested_scopes: alloc::vec![BreakGlassRecoveryScope::Repair],
            requested_ttl_secs: 300,
            is_delegation_requested: false,
            prev_audit_receipt_ref: None,
            now_ms: now_ms + 1_000,
            proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
                key_id: alloc::string::String::from("yubikey-console"),
                root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
                local_console_tty: alloc::string::String::from("/dev/ttyS0"),
                challenge_nonce_hex: challenge.nonce_hex.clone(),
                signature_bytes: sig,
            },
        };
        let _ = machine.execute(&req, &ports).expect("recovery beyond 1024 lifetime drills succeeds");
        assert_eq!(machine.active_used_nonce_count(), 1);
        last_challenge_nonce = nonce;
        last_challenge_hex = challenge.nonce_hex;
        last_now_ms = now_ms + 1_000;
    }

    // Replaying the most recent UNEXPIRED consumed nonce MUST STILL deny with replay error!
    let replay_sig = oracle.sign_challenge("node-01", 5, "yubikey-console", "/dev/ttyS0", &last_challenge_nonce);
    let replay_req = BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from("unexpired-replay-attempt"),
        requested_scopes: alloc::vec![BreakGlassRecoveryScope::Repair],
        requested_ttl_secs: 300,
        is_delegation_requested: false,
        prev_audit_receipt_ref: None,
        now_ms: last_now_ms + 500,
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_hex: last_challenge_hex.clone(),
            signature_bytes: replay_sig.clone(),
        },
    };
    let replay_err = machine.execute(&replay_req, &ports).expect_err("unexpired replay must deny");
    assert!(matches!(replay_err, crate::SecretError::Unauthorized(ref m) if m.contains("replay denied")));

    // Replaying that same nonce AFTER expiry ALSO denies (pruned from used map AND absent from
    // pending map -> unknown/not-issued).
    let expired_replay_req = BreakGlassRecoveryRequest {
        now_ms: last_now_ms + ttl_ms + 1_000,
        proof: BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_hex: last_challenge_hex,
            signature_bytes: replay_sig,
        },
        ..replay_req
    };
    let post_exp_err = machine.execute(&expired_replay_req, &ports).expect_err("expired replay must deny");
    assert!(matches!(post_exp_err, crate::SecretError::Unauthorized(ref m) if m.contains("not issued")));
}
