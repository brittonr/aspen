//! Hardware attestation, ephemeral lease, and `2-of-4` FROST/Shamir custody tests.

// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[test]
fn ephemeral_lease_policy_enforces_hardware_verifier_port_and_denies_unwired_or_self_asserted() {
    let now_ms = 1_700_000_000_000;
    let oracle = super::TestHardwareAttestationOracle {
        is_hardware_backed: true,
        device_secret: [0x55; 32],
    };
    let valid = crate::EphemeralLeaseRequest {
        principal: alloc::string::String::from("aspen-agent"),
        requested_ttl_secs: crate::MAX_EPHEMERAL_LEASE_TTL_SECS,
        is_standing_credential: false,
        request_digest_blake3: alloc::string::String::from(super::ACTION_DIGEST),
        hardware_attestation: Some(super::signed_hw_attestation(
            &oracle,
            crate::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
            now_ms,
        )),
        now_ms,
    };

    let unwired_err = crate::validate_ephemeral_lease_request(&valid, &crate::UnwiredHardwareAttestationVerifier)
        .expect_err("unwired verifier must deny fail-closed");
    assert!(matches!(unwired_err, crate::SecretError::Unauthorized(ref m) if m.contains("not hardware-backed")));

    let raw_forged_json = alloc::format!(
        r#"{{"root_kind":"iphone-secure-enclave-faceid","cohort_ref":"c1","request_digest_blake3":"{}","attestation_payload_bytes":[1,2,3],"attested_at_ms":1,"is_hardware_verified":true}}"#,
        super::ACTION_DIGEST
    );
    assert!(serde_json::from_str::<crate::HardwareAttestationEvidence>(&raw_forged_json).is_err());

    let witness = crate::validate_ephemeral_lease_request(&valid, &oracle).expect("valid hardware attestation admits");
    assert_eq!(witness.root_kind(), crate::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId);

    let mut standing = valid.clone();
    standing.is_standing_credential = true;
    let err = crate::validate_ephemeral_lease_request(&standing, &oracle).expect_err("standing credential must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("standing credentials")));

    let mut over_ttl = valid.clone();
    over_ttl.requested_ttl_secs = 901;
    let err = crate::validate_ephemeral_lease_request(&over_ttl, &oracle).expect_err("over-15m TTL must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("900s")));

    let mut forged_payload = valid;
    forged_payload.hardware_attestation = Some(crate::HardwareAttestationEvidence {
        root_kind: crate::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
        cohort_ref: alloc::string::String::from("prod-cohort-1"),
        request_digest_blake3: alloc::string::String::from(super::ACTION_DIGEST),
        attestation_payload_bytes: alloc::vec![0xFF; 32],
        attested_at_ms: now_ms.saturating_sub(5_000),
    });
    let err = crate::validate_ephemeral_lease_request(&forged_payload, &oracle).expect_err("forged payload must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("cryptographic verification failed")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn two_of_four_domain_kek_split_and_reconstruct_denies_one_share_duplicate_and_tamper() {
    let kek = crate::ClusterKek::from_bytes([0x42; 32]);
    let entropy = [0x99; 32];
    let shares = crate::split_root_kek_two_of_four(&kek, &entropy).expect("2-of-4 split succeeds");
    assert_eq!(shares.len(), 4);
    assert_eq!(shares[0].domain_slot, crate::CustodyDomainSlot::IphoneSecureEnclaveFaceId);
    assert_eq!(shares[1].domain_slot, crate::CustodyDomainSlot::MacProAppleSiliconSecureEnclave);
    assert_eq!(shares[2].domain_slot, crate::CustodyDomainSlot::PhysicalFido2YubiKey);
    assert_eq!(shares[3].domain_slot, crate::CustodyDomainSlot::OfflineMetalPaperRecoveryShard);
    assert!(alloc::format!("{:?}", shares[0]).contains("[REDACTED]"));

    let commitment_hex = crate::identity::encoding::encode_lower_hex(&crate::compute_kek_commitment(kek.as_bytes()));
    let (recovered, receipt) = crate::reconstruct_root_kek_two_of_four(
        &commitment_hex,
        &[shares[0].clone(), shares[2].clone()],
        1_700_000_000_000,
    )
    .expect("2-of-4 reconstruction succeeds");
    assert_eq!(recovered.as_bytes(), kek.as_bytes());
    assert_eq!(receipt.participating_indices, alloc::vec![1, 3]);

    let err = crate::reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[0].clone()], 1_700_000_000_000)
        .expect_err("1-of-4 must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("at least 2")));

    let err = crate::reconstruct_root_kek_two_of_four(
        &commitment_hex,
        &[shares[0].clone(), shares[0].clone()],
        1_700_000_000_000,
    )
    .expect_err("duplicate shard must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("duplicate custody domain")));

    let mut tampered = shares[3].clone();
    tampered.share.payload[0] ^= 0xFF;
    let err =
        crate::reconstruct_root_kek_two_of_four(&commitment_hex, &[shares[1].clone(), tampered], 1_700_000_000_000)
            .expect_err("tampered share must deny");
    assert!(matches!(err, crate::SecretError::Crypto(ref m) if m.contains("commitment")));
}

fn sample_frost_submissions(
    att_oracle: &super::TestHardwareAttestationOracle,
    now_ms: u64,
) -> (crate::FrostPartialSignatureSubmission, crate::FrostPartialSignatureSubmission) {
    let iphone_share = crate::FrostPartialSignatureSubmission {
        domain_slot: crate::CustodyDomainSlot::IphoneSecureEnclaveFaceId,
        shard_index: 1,
        group_commitment_blake3: alloc::string::String::from(super::GROUP_COMMITMENT),
        action_digest_blake3: alloc::string::String::from(super::ACTION_DIGEST),
        partial_signature_bytes: alloc::vec![0x11; 32],
        hardware_attestation: Some(super::signed_hw_attestation(
            att_oracle,
            crate::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
            now_ms,
        )),
    };
    let offline_metal_share = crate::FrostPartialSignatureSubmission {
        domain_slot: crate::CustodyDomainSlot::OfflineMetalPaperRecoveryShard,
        shard_index: 4,
        group_commitment_blake3: alloc::string::String::from(super::GROUP_COMMITMENT),
        action_digest_blake3: alloc::string::String::from(super::ACTION_DIGEST),
        partial_signature_bytes: alloc::vec![0x44; 32],
        hardware_attestation: None,
    };
    debug_assert_ne!(iphone_share.shard_index, offline_metal_share.shard_index);
    debug_assert!(iphone_share.hardware_attestation.is_some());
    (iphone_share, offline_metal_share)
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn frost_root_quorum_enforces_iphone_primary_anchor_two_of_four_and_verified_attestation() {
    let now_ms = 1_700_000_000_000;
    let att_oracle = super::TestHardwareAttestationOracle {
        is_hardware_backed: true,
        device_secret: [0x66; 32],
    };
    let secondary = alloc::vec![crate::SecondaryApproverEnrollment {
        approver_id: alloc::string::String::from("pixel-fold-secondary"),
        root_kind: crate::HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary,
        key_commitment_blake3: alloc::string::String::from(super::PROOF_HEX),
    }];
    let mut policy = crate::RootCustodyDomainPolicy::canonical_two_of_four(
        alloc::string::String::from(super::GROUP_COMMITMENT),
        secondary,
    )
    .expect("canonical policy validates");
    let (iphone_share, offline_metal_share) = sample_frost_submissions(&att_oracle, now_ms);

    let frost_verifier = super::TestFrostVerifier { accept: true };
    let unwired_ports = crate::FrostQuorumVerifierPorts {
        frost_verifier: &frost_verifier,
        attestation_verifier: &crate::UnwiredHardwareAttestationVerifier,
    };
    let err = crate::verify_frost_root_quorum(&policy, &unwired_ports, &crate::FrostRootQuorumRequest {
        action_kind: crate::FrostRootActionKind::TrustAnchorAdmission,
        action_digest_blake3: super::ACTION_DIGEST,
        submissions: &[iphone_share.clone(), offline_metal_share.clone()],
        now_ms,
    })
    .expect_err("unwired attestation port must deny interactive FROST share");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("not hardware-backed")));

    let ports = crate::FrostQuorumVerifierPorts {
        frost_verifier: &frost_verifier,
        attestation_verifier: &att_oracle,
    };
    let receipt = crate::verify_frost_root_quorum(&policy, &ports, &crate::FrostRootQuorumRequest {
        action_kind: crate::FrostRootActionKind::TrustAnchorAdmission,
        action_digest_blake3: super::ACTION_DIGEST,
        submissions: &[iphone_share.clone(), offline_metal_share.clone()],
        now_ms,
    })
    .expect("2-of-4 FROST quorum succeeds");
    assert_eq!(receipt.non_claims, crate::FROST_CRYPTO_NON_CLAIMS);
    assert_eq!(receipt.participating_indices, alloc::vec![1, 4]);

    let mut spoofed_root_iphone = iphone_share;
    spoofed_root_iphone.hardware_attestation = Some(super::signed_hw_attestation(
        &att_oracle,
        crate::HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary,
        now_ms,
    ));
    let err = crate::verify_frost_root_quorum(&policy, &ports, &crate::FrostRootQuorumRequest {
        action_kind: crate::FrostRootActionKind::RootPolicyRotation,
        action_digest_blake3: super::ACTION_DIGEST,
        submissions: &[spoofed_root_iphone, offline_metal_share],
        now_ms,
    })
    .expect_err("cross-domain attestation spoof must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("does not match custody domain")));

    policy.primary_pocket_anchor = crate::CustodyDomainSlot::AndroidStrongBoxSecondary;
    let err = policy.validate().expect_err("displacing Shard 1 must deny");
    assert!(matches!(err, crate::SecretError::Validation(ref m) if m.contains("Shard 1")));
}
