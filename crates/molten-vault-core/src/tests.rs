fn sample_acl(machines: &[&str], units: &[&str]) -> crate::SecretAcl {
    crate::SecretAcl {
        allowed_machines: machines.iter().map(|m| alloc::string::String::from(*m)).collect(),
        allowed_units: units.iter().map(|u| alloc::string::String::from(*u)).collect(),
        max_lease_secs: crate::DEFAULT_LEASE_SECS,
        allow_offline_cache: false,
    }
}

fn deterministic_entropy(seed: u8) -> crate::EnvelopeEntropy {
    crate::EnvelopeEntropy {
        dek: [seed.wrapping_add(1); 32],
        nonce: [seed.wrapping_add(2); 12],
        dek_nonce: [seed.wrapping_add(3); 12],
    }
}

fn seal_test(
    kek: &crate::ClusterKek,
    id: &crate::SecretId,
    version: u64,
    plaintext: &[u8],
    seed: u8,
) -> crate::EnvelopeCiphertext {
    crate::seal_secret(crate::SealRequest {
        kek,
        id,
        version,
        plaintext,
        now_ms: 1_000,
        entropy: deterministic_entropy(seed),
    })
    .expect("seal")
}

#[test]
fn seal_open_roundtrip_and_dek_nonce_aad_binding() {
    let kek = crate::ClusterKek::from_bytes([0x42; 32]);
    let id = crate::SecretId::parse("shared/postgres/password").expect("valid id");
    let plaintext = b"super-secret-aspen-password-v1";

    let envelope = seal_test(&kek, &id, 1, plaintext, 7);
    let opened = crate::open_secret(&kek, &id, &envelope).expect("open");
    assert_eq!(opened.as_bytes(), plaintext);

    let aad_a = crate::canonical_payload_aad(&id, 1, &envelope.dek_nonce);
    let mut other_dek_nonce = envelope.dek_nonce.clone();
    other_dek_nonce[0] ^= 0xff;
    let aad_b = crate::canonical_payload_aad(&id, 1, &other_dek_nonce);
    assert_ne!(aad_a, aad_b);

    let mut bad_ct = envelope.clone();
    bad_ct.ciphertext[0] ^= 0x01;
    assert!(matches!(crate::open_secret(&kek, &id, &bad_ct), Err(crate::SecretError::Crypto(_))));

    let mut bad_dek = envelope.clone();
    bad_dek.wrapped_dek[0] ^= 0x01;
    assert!(matches!(crate::open_secret(&kek, &id, &bad_dek), Err(crate::SecretError::Crypto(_))));

    let wrong_kek = crate::ClusterKek::from_bytes([0x99; 32]);
    assert!(matches!(crate::open_secret(&wrong_kek, &id, &envelope), Err(crate::SecretError::Crypto(_))));

    let other_id = crate::SecretId::parse("shared/postgres/other").expect("valid id");
    assert!(matches!(crate::open_secret(&kek, &other_id, &envelope), Err(crate::SecretError::Crypto(_))));
}

#[test]
fn debug_formatting_redacts_sensitive_buffers() {
    let kek = crate::ClusterKek::from_bytes([0xaa; 32]);
    let cap_key = crate::CapabilityAuthorityKey::derive_from_kek(&kek);
    let plaintext = crate::SecretPlaintext::new(b"TOP_SECRET_VALUE_999".to_vec());
    let entropy = deterministic_entropy(3);
    let id = crate::SecretId::parse("machine:aspen1/tls/key").expect("valid id");
    let env = seal_test(&kek, &id, 1, plaintext.as_bytes(), 5);

    assert_eq!(alloc::format!("{kek:?}"), "ClusterKek([REDACTED])");
    assert_eq!(alloc::format!("{cap_key:?}"), "CapabilityAuthorityKey([REDACTED])");
    assert_eq!(alloc::format!("{plaintext:?}"), "SecretPlaintext([REDACTED])");
    assert_eq!(alloc::format!("{entropy:?}"), "EnvelopeEntropy([REDACTED])");
    let env_dbg = alloc::format!("{env:?}");
    assert!(env_dbg.contains("[REDACTED]"));
    assert!(!env_dbg.contains("TOP_SECRET_VALUE_999"));
}

#[test]
fn catalog_acl_rotation_and_revocation() {
    let kek = crate::ClusterKek::from_bytes([0x11; 32]);
    let mut catalog = crate::SecretCatalog::new();
    let id = crate::SecretId::parse("shared/postgres/password").expect("valid id");
    let acl = sample_acl(&["aspen1", "aspen2"], &["postgres.service"]);

    let notif1 = catalog
        .put_or_rotate(crate::PutSecretInput {
            id: id.clone(),
            envelope: seal_test(&kek, &id, 1, b"pass-v1", 1),
            acl: acl.clone(),
            actor: "operator",
            now_ms: 100,
        })
        .expect("put v1");
    assert_eq!(notif1.version, 1);

    let dup_res = catalog.put_or_rotate(crate::PutSecretInput {
        id: id.clone(),
        envelope: seal_test(&kek, &id, 1, b"pass-dup", 2),
        acl: acl.clone(),
        actor: "operator",
        now_ms: 110,
    });
    assert!(matches!(
        dup_res,
        Err(crate::SecretError::VersionMismatch {
            expected: 2,
            provided: 1
        })
    ));

    let auth = catalog.authorize_fetch(&id, "aspen1", "postgres.service", 200).expect("authorized fetch");
    assert_eq!(auth.reveal_receipt.decision, crate::VaultRevealDecision::Pass);
    assert!(auth.encrypted_ref.ciphertext_ref.starts_with("blake3:"));
    assert!(matches!(
        catalog.authorize_fetch(&id, "rogue", "postgres.service", 210),
        Err(crate::SecretError::Unauthorized(_))
    ));
    assert!(matches!(
        catalog.authorize_fetch(&id, "aspen1", "wrong.service", 220),
        Err(crate::SecretError::Unauthorized(_))
    ));

    let notif2 = catalog
        .put_or_rotate(crate::PutSecretInput {
            id: id.clone(),
            envelope: seal_test(&kek, &id, 2, b"pass-v2", 3),
            acl,
            actor: "operator",
            now_ms: 300,
        })
        .expect("rotate v2");
    assert_eq!(notif2.version, 2);

    catalog.revoke_machine("aspen1", "operator", "compromised", 400).expect("revoke");
    assert!(matches!(
        catalog.authorize_fetch(&id, "aspen1", "postgres.service", 410),
        Err(crate::SecretError::MachineRevoked(_))
    ));
    assert!(catalog.restore_machine("aspen1", "operator", 500).expect("restore"));
    assert!(catalog.authorize_fetch(&id, "aspen1", "postgres.service", 510).is_ok());
}

#[test]
fn audit_ring_buffer_is_bounded_and_metadata_is_plaintext_free() {
    let kek = crate::ClusterKek::from_bytes([0x22; 32]);
    let mut catalog = crate::SecretCatalog::new();
    let id = crate::SecretId::parse("shared/api/key").expect("valid id");
    let acl = sample_acl(&["aspen1"], &["api.service"]);
    catalog
        .put_or_rotate(crate::PutSecretInput {
            id: id.clone(),
            envelope: seal_test(&kek, &id, 1, b"SECRET_API_KEY_XYZ", 4),
            acl,
            actor: "operator",
            now_ms: 100,
        })
        .expect("put");

    let meta_json = serde_json::to_string(&catalog.list_metadata()).expect("serialize");
    assert!(!meta_json.contains("SECRET_API_KEY_XYZ"));

    let deny_receipt = crate::build_reveal_receipt(&crate::RevealReceiptInput {
        decision: crate::VaultRevealDecision::Deny,
        secret_id: &id,
        envelope: None,
        requester_machine: "rogue",
        requester_unit: "api.service",
        capability_claim_ref: None,
        reason: Some(alloc::string::String::from("machine_not_authorized")),
        timestamp_ms: 600,
    });
    assert!(deny_receipt.encrypted_ref.is_none());

    for idx in 0..(crate::MAX_AUDIT_EVENTS + 32) {
        let fetched = catalog.authorize_fetch(&id, "aspen1", "api.service", 1_000 + idx);
        assert!(fetched.is_ok());
    }
    assert_eq!(catalog.audit_len(), crate::MAX_AUDIT_EVENTS);
    let recent = catalog.audit_log(10);
    assert_eq!(recent.len(), 10);
    assert!(recent.iter().all(|e| matches!(e.action, crate::SecretAuditAction::Fetch)));
    assert!(recent.iter().all(|e| matches!(e.outcome, crate::SecretAuditOutcome::Allowed)));
}

#[test]
fn capability_token_authorization_is_fail_closed() {
    let kek = crate::ClusterKek::from_bytes([0x33; 32]);
    let cap_key = crate::CapabilityAuthorityKey::derive_from_kek(&kek);
    let id = crate::SecretId::new(crate::SecretScope::Shared, "redis", "token").expect("valid id");
    let acl = sample_acl(&["aspen1"], &["redis.service"]);

    let mut catalog = crate::SecretCatalog::new();
    catalog
        .put_or_rotate(crate::PutSecretInput {
            id: id.clone(),
            envelope: seal_test(&kek, &id, 1, b"redis-secret", 9),
            acl,
            actor: "operator",
            now_ms: 100,
        })
        .expect("put");

    let claims = crate::CapabilityClaims {
        token_id: alloc::string::String::from("cap-001"),
        machine: alloc::string::String::from("aspen1"),
        unit: alloc::string::String::from("redis.service"),
        secret_id: id.clone(),
        expires_ms: 5_000,
    };
    let token = crate::issue_capability_token(&cap_key, &claims).expect("issue token");

    let verified = crate::verify_capability_token(&crate::VerifyCapabilityInput {
        key: &cap_key,
        token: &token,
        expected_id: &id,
        expected_machine: "aspen1",
        expected_unit: "redis.service",
        now_ms: 2_000,
    })
    .expect("verify");
    assert!(verified.claim_ref.starts_with("blake3:"));

    let auth = catalog
        .authorize_fetch_with_capability(&crate::FetchAuthorizationInput {
            id: &id,
            machine: "aspen1",
            unit: "redis.service",
            capability_token: Some(&token),
            capability_key: Some(&cap_key),
            now_ms: 2_000,
        })
        .expect("authorized with cap");
    assert_eq!(auth.reveal_receipt.capability_claim_ref.as_deref(), Some(verified.claim_ref.as_str()));

    let expired = catalog.authorize_fetch_with_capability(&crate::FetchAuthorizationInput {
        id: &id,
        machine: "aspen1",
        unit: "redis.service",
        capability_token: Some(&token),
        capability_key: Some(&cap_key),
        now_ms: 5_000,
    });
    assert!(matches!(expired, Err(crate::SecretError::Unauthorized(_))));

    let mut tampered = token;
    tampered.push('0');
    let bad = catalog.authorize_fetch_with_capability(&crate::FetchAuthorizationInput {
        id: &id,
        machine: "aspen1",
        unit: "redis.service",
        capability_token: Some(&tampered),
        capability_key: Some(&cap_key),
        now_ms: 2_000,
    });
    assert!(matches!(bad, Err(crate::SecretError::Unauthorized(_))));
}

#[test]
fn gf256_field_inverses_and_arithmetic_exhaustive() {
    assert_eq!(crate::threshold::gf256_inv(0), 0);
    for a in 1..=255_u8 {
        let inv = crate::threshold::gf256_inv(a);
        assert_eq!(crate::threshold::gf256_mul(a, inv), 1, "a={a}, inv={inv}");
        assert_eq!(crate::threshold::gf256_div(a, a), 1, "a={a}");
    }
    // Verify known AES GF(256) test vector: 0x57 * 0x83 == 0xc1.
    assert_eq!(crate::threshold::gf256_mul(0x57, 0x83), 0xc1);
    assert_eq!(crate::threshold::gf256_div(0xc1, 0x83), 0x57);
}

#[test]
fn shamir_2_of_3_kek_split_combine_and_fail_closed_security() {
    let mut kek = [0_u8; 32];
    for (idx, slot) in kek.iter_mut().enumerate() {
        *slot = u8::try_from(idx.wrapping_mul(7).wrapping_add(0x23) & 0xff).expect("u8");
    }
    let entropy: [u8; 32] = [
        0x19, 0x84, 0x00, 0xf2, 0x3b, 0xa7, 0x55, 0xee, 0x01, 0x9c, 0x44, 0xd1, 0x7a, 0x62, 0xbc, 0x08, 0xfe, 0x11,
        0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    ];

    // 2-of-3 shares (e.g. aspen1, aspen2, britton-mac-pro).
    let shares = crate::split_kek(&kek, 2, 3, &entropy).expect("split 2-of-3");
    assert_eq!(shares.len(), 3);
    assert_eq!(shares[0].index, 1);
    assert_eq!(shares[1].index, 2);
    assert_eq!(shares[2].index, 3);

    // Every pair (1,2), (1,3), (2,3) and reverse order + all 3 recover exact KEK.
    for pair in [
        [shares[0].clone(), shares[1].clone()],
        [shares[0].clone(), shares[2].clone()],
        [shares[1].clone(), shares[2].clone()],
        [shares[2].clone(), shares[0].clone()],
    ] {
        let recovered = crate::combine_kek(&pair).expect("combine pair");
        assert_eq!(*recovered, kek);
    }
    let recovered_all = crate::combine_kek(&shares).expect("combine all 3");
    assert_eq!(*recovered_all, kek);

    // JSON roundtrip + deny_unknown_fields + Debug redaction.
    let share_json = serde_json::to_string(&shares[0]).expect("serialize share");
    let roundtrip: crate::KekShare = serde_json::from_str(&share_json).expect("deserialize share");
    assert_eq!(roundtrip, shares[0]);
    let debug_str = alloc::format!("{:?}", shares[0]);
    assert!(debug_str.contains("[REDACTED]"));
    let payload_hex = crate::identity::encoding::encode_lower_hex(&shares[0].payload);
    assert!(!debug_str.contains(&payload_hex));
    let mut bad_json_val: serde_json::Value = serde_json::from_str(&share_json).expect("value");
    bad_json_val["rogue_field"] = serde_json::json!(true);
    assert!(serde_json::from_value::<crate::KekShare>(bad_json_val).is_err());

    // 1-of-3 fails closed.
    assert!(matches!(
        crate::combine_kek(&shares[..1]),
        Err(crate::ThresholdError::InsufficientShares {
            required: 2,
            provided: 1
        })
    ));

    // Duplicate share x-coordinate fails closed.
    assert!(matches!(
        crate::combine_kek(&[shares[0].clone(), shares[0].clone()]),
        Err(crate::ThresholdError::DuplicateShareIndex(1))
    ));

    // 1-bit tampered share fails commitment verification.
    let mut tampered = shares[1].clone();
    tampered.payload[15] ^= 0x01;
    assert_eq!(
        crate::combine_kek(&[shares[0].clone(), tampered.clone()]),
        Err(crate::ThresholdError::CommitmentMismatch)
    );
    // Tampered extra 3rd share ALSO fails closed!
    assert_eq!(
        crate::combine_kek(&[shares[0].clone(), shares[2].clone(), tampered]),
        Err(crate::ThresholdError::CommitmentMismatch)
    );

    // Shares from different KEKs fail closed.
    let other_kek = [0x99_u8; 32];
    let other_shares = crate::split_kek(&other_kek, 2, 3, &entropy).expect("split other");
    assert!(matches!(
        crate::combine_kek(&[shares[0].clone(), other_shares[1].clone()]),
        Err(crate::ThresholdError::InconsistentShareSet(_))
    ));

    // Invalid parameters and short entropy fail closed.
    assert!(matches!(crate::split_kek(&kek, 1, 3, &entropy), Err(crate::ThresholdError::InvalidParameters(_))));
    assert!(matches!(crate::split_kek(&kek, 4, 3, &entropy), Err(crate::ThresholdError::InvalidParameters(_))));
    assert!(matches!(
        crate::split_kek(&kek, 2, 3, &entropy[..31]),
        Err(crate::ThresholdError::InsufficientEntropy {
            required: 32,
            provided: 31
        })
    ));

    // 3-of-5 higher threshold check.
    let entropy_3_of_5 = [0x5a_u8; 64];
    let shares_5 = crate::split_kek(&kek, 3, 5, &entropy_3_of_5).expect("split 3-of-5");
    assert_eq!(shares_5.len(), 5);
    assert!(matches!(
        crate::combine_kek(&shares_5[..2]),
        Err(crate::ThresholdError::InsufficientShares {
            required: 3,
            provided: 2
        })
    ));
    let rec_5 =
        crate::combine_kek(&[shares_5[0].clone(), shares_5[2].clone(), shares_5[4].clone()]).expect("combine 3-of-5");
    assert_eq!(*rec_5, kek);
}

#[test]
fn uki_attestation_policy_enforces_approved_hashes_and_backwards_compat() {
    let uki_a = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let uki_b = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let uki_rogue = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    // Default empty policy is backwards-compatible (does not require UKI).
    let default_policy = crate::ApprovedUkiPolicy::default();
    assert_eq!(default_policy.verify("aspen2", None), Ok(crate::UkiAttestationOutcome::NotRequired));

    // Per-machine allowlist (require_uki_attestation == false): aspen2 enforced, aspen3 unconstrained.
    let mut policy = crate::ApprovedUkiPolicy::new(false);
    policy
        .approve_machine_uki("aspen2", crate::ApprovedUkiHash::parse(uki_a).expect("valid hash"))
        .expect("approve a");
    policy
        .approve_machine_uki("aspen2", crate::ApprovedUkiHash::parse(uki_b).expect("valid hash"))
        .expect("approve b");
    policy.validate().expect("validate policy");

    assert_eq!(
        policy.verify("aspen2", Some(uki_a)),
        Ok(crate::UkiAttestationOutcome::Verified {
            measured_uki_blake3: crate::ApprovedUkiHash::parse(uki_a).expect("hash"),
        })
    );
    assert_eq!(
        policy.verify("aspen2", Some(uki_b)),
        Ok(crate::UkiAttestationOutcome::Verified {
            measured_uki_blake3: crate::ApprovedUkiHash::parse(uki_b).expect("hash"),
        })
    );
    assert_eq!(policy.verify("aspen3", None), Ok(crate::UkiAttestationOutcome::NotRequired));

    // Missing, malformed, or unapproved hash denied fail-closed.
    assert!(matches!(policy.verify("aspen2", None), Err(crate::UkiAttestationDenial::MissingMeasurement { .. })));
    assert!(matches!(
        policy.verify("aspen2", Some("not-a-blake3-hash")),
        Err(crate::UkiAttestationDenial::MalformedDigest { .. })
    ));
    assert!(matches!(
        policy.verify("aspen2", Some(&uki_a.to_ascii_uppercase())),
        Err(crate::UkiAttestationDenial::MalformedDigest { .. })
    ));
    assert!(matches!(
        policy.verify("aspen2", Some(uki_rogue)),
        Err(crate::UkiAttestationDenial::UnapprovedUkiHash { .. })
    ));

    // Global require_uki_attestation == true denies machines without configured hashes.
    let mut strict_policy = policy.clone();
    strict_policy.require_uki_attestation = true;
    assert!(matches!(
        strict_policy.verify("aspen3", None),
        Err(crate::UkiAttestationDenial::MissingMeasurement { .. })
    ));
    assert!(matches!(
        strict_policy.verify("aspen3", Some(uki_a)),
        Err(crate::UkiAttestationDenial::NoApprovedUkiForMachine { .. })
    ));

    // JSON serialization roundtrip + deny_unknown_fields.
    let json = serde_json::to_string(&strict_policy).expect("serialize policy");
    let decoded: crate::ApprovedUkiPolicy = serde_json::from_str(&json).expect("deserialize policy");
    assert_eq!(decoded, strict_policy);
    assert!(serde_json::from_str::<crate::ApprovedUkiPolicy>(r#"{"require_uki_attestation":true,"extra":1}"#).is_err());
}

#[test]
fn five_node_replicated_catalog_quorum_survival_and_catch_up() {
    assert_eq!(crate::quorum_size(5), 3);

    let kek = crate::ClusterKek::from_bytes([0x5a; 32]);
    let auth_key = crate::VaultReplicationAuthKey::derive_from_kek(&kek);
    let wrong_auth_key = crate::VaultReplicationAuthKey::from_bytes([0x22; 32]);
    assert_eq!(alloc::format!("{auth_key:?}"), "VaultReplicationAuthKey([REDACTED])");

    let replica_names = ["aspen1", "aspen2", "aspen3", "britton-desktop", "britton-mac-pro"];
    let allowed_replicas: alloc::collections::BTreeSet<alloc::string::String> =
        replica_names.iter().map(|s| alloc::string::String::from(*s)).collect();
    let mut nodes: alloc::vec::Vec<crate::VaultReplicationState> = replica_names
        .into_iter()
        .map(|name| crate::VaultReplicationState::new(name).expect("init replica"))
        .collect();

    let id = crate::SecretId::parse("shared/postgres/password").expect("id");
    let acl = sample_acl(&["aspen1", "aspen2", "aspen3", "britton-desktop", "britton-mac-pro"], &["postgres.service"]);

    // Step 1: All 5 nodes replicate initial PutSecret (index 1, term 1).
    let env_v1 = seal_test(&kek, &id, 1, b"PG_SUPER_SECRET_V1", 10);
    let e1 = nodes[0]
        .propose_and_apply(1, &auth_key, crate::VaultReplicationCommand::PutSecret {
            id: id.clone(),
            envelope: env_v1,
            acl: acl.clone(),
            actor: alloc::string::String::from("ops"),
            now_ms: 1_000,
        })
        .expect("propose put v1");
    let root_after_e1 = nodes[0].catalog_root_blake3.clone();
    for follower in &mut nodes[1..] {
        follower.apply_entry(&e1, &auth_key, &allowed_replicas).expect("apply e1");
        assert_eq!(follower.catalog_root_blake3, root_after_e1);
    }

    // Step 2: Nodes 3 & 4 go offline (2 nodes down); 3-of-5 quorum (nodes 0, 1, 2) survives!
    nodes[0].advance_term(2).expect("advance term to 2");
    let env_v2 = seal_test(&kek, &id, 2, b"PG_SUPER_SECRET_V2", 20);
    let e2 = nodes[0]
        .propose_and_apply(2, &auth_key, crate::VaultReplicationCommand::RotateSecret {
            id: id.clone(),
            envelope: env_v2,
            acl: None,
            actor: alloc::string::String::from("ops"),
            now_ms: 2_000,
        })
        .expect("propose rotate v2");

    let lease = {
        let mut probe = nodes[0].catalog.clone();
        crate::issue_lease(&mut probe, &crate::IssueLeaseInput {
            id: &id,
            machine: "aspen2",
            unit: "postgres.service",
            requested_ttl_secs: Some(300),
            actor: "ops",
            now_ms: 2_500,
        })
        .expect("issue lease")
    };
    let e3 = nodes[0]
        .propose_and_apply(2, &auth_key, crate::VaultReplicationCommand::IssueLease {
            lease: lease.clone(),
            actor: alloc::string::String::from("ops"),
        })
        .expect("propose issue lease");
    let e4 = nodes[0]
        .propose_and_apply(2, &auth_key, crate::VaultReplicationCommand::RevokeMachine {
            machine: alloc::string::String::from("aspen3"),
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("maintenance"),
            now_ms: 3_000,
        })
        .expect("propose revoke machine");
    let e5 = nodes[0]
        .propose_and_apply(2, &auth_key, crate::VaultReplicationCommand::RestoreMachine {
            machine: alloc::string::String::from("aspen3"),
            actor: alloc::string::String::from("ops"),
            now_ms: 3_500,
        })
        .expect("propose restore machine");
    let e6 = nodes[0]
        .propose_and_apply(2, &auth_key, crate::VaultReplicationCommand::RevokeLease {
            lease_id: lease.lease_id.clone(),
            actor: alloc::string::String::from("ops"),
            reason: alloc::string::String::from("rotated"),
            now_ms: 4_000,
        })
        .expect("propose revoke lease");

    // Replicate to nodes 1 & 2 (quorum = 3 of 5 met while nodes 3 & 4 are offline).
    let root_after_e6 = nodes[0].catalog_root_blake3.clone();
    let mut acked = 1_usize;
    for follower in &mut nodes[1..3] {
        for entry in [&e2, &e3, &e4, &e5, &e6] {
            follower.apply_entry(entry, &auth_key, &allowed_replicas).expect("follower apply");
        }
        assert_eq!(follower.catalog_root_blake3, root_after_e6);
        acked += 1;
    }
    assert!(acked >= crate::quorum_size(nodes.len()));

    // Step 3: Node 3 rejoins and catches up via incremental VaultPeerDelta::Entries!
    let delta_entries =
        nodes[0].build_peer_delta(nodes[3].last_applied_index, Some(&nodes[3].catalog_root_blake3), &auth_key);
    assert!(matches!(delta_entries, crate::VaultPeerDelta::Entries { ref entries, .. } if entries.len() == 5));
    let applied_n3 = nodes[3]
        .apply_peer_delta(&delta_entries, &auth_key, &allowed_replicas)
        .expect("node 3 delta catch-up");
    assert_eq!(applied_n3, 5);
    assert_eq!(nodes[3].last_applied_index, 6);
    assert_eq!(nodes[3].catalog_root_blake3, nodes[0].catalog_root_blake3);

    // Step 4: Leader compacts log through index 5, so Node 4 (still at index 1) catches up via
    // verified VaultPeerDelta::Snapshot!
    let evicted = nodes[0].compact_through(5).expect("compact log");
    assert_eq!(evicted, 5);
    let delta_snap =
        nodes[0].build_peer_delta(nodes[4].last_applied_index, Some(&nodes[4].catalog_root_blake3), &auth_key);
    assert!(matches!(delta_snap, crate::VaultPeerDelta::Snapshot { .. }));
    let applied_n4 = nodes[4]
        .apply_peer_delta(&delta_snap, &auth_key, &allowed_replicas)
        .expect("node 4 snapshot catch-up");
    assert_eq!(applied_n4, 1);
    assert_eq!(nodes[4].last_applied_index, 6);
    assert_eq!(nodes[4].catalog_root_blake3, nodes[0].catalog_root_blake3);

    // Up-to-date delta returns 0 applied and NEVER advances current_term from unsigned header!
    let up_to_date = crate::VaultPeerDelta::UpToDate {
        schema: alloc::string::String::from(crate::VAULT_PEER_DELTA_SCHEMA),
        current_term: u64::MAX,
        last_applied_index: nodes[4].last_applied_index,
        catalog_root_blake3: nodes[4].catalog_root_blake3.clone(),
    };
    assert_eq!(nodes[4].apply_peer_delta(&up_to_date, &auth_key, &allowed_replicas).expect("up to date"), 0);
    assert_eq!(nodes[4].current_term, 2);

    // Fencing, auth & tamper fail-closed checks:
    // 1. Stale term rejected.
    let env_v3 = seal_test(&kek, &id, 3, b"PG_SUPER_SECRET_V3", 30);
    let stale_term_res = nodes[0].propose_and_apply(1, &auth_key, crate::VaultReplicationCommand::RotateSecret {
        id: id.clone(),
        envelope: env_v3.clone(),
        acl: None,
        actor: alloc::string::String::from("ops"),
        now_ms: 5_000,
    });
    assert!(matches!(stale_term_res, Err(crate::SecretError::Validation(_))));

    // 2. Term = u64::MAX / jump > MAX_TERM_JUMP rejected (anti-lockout DoS).
    let lockout_res = nodes[0].propose_and_apply(u64::MAX, &auth_key, crate::VaultReplicationCommand::RotateSecret {
        id: id.clone(),
        envelope: env_v3.clone(),
        acl: None,
        actor: alloc::string::String::from("ops"),
        now_ms: 5_000,
    });
    assert!(matches!(lockout_res, Err(crate::SecretError::Validation(_))));
    assert!(matches!(
        nodes[0].advance_term(2 + crate::MAX_TERM_JUMP + 1),
        Err(crate::SecretError::Validation(_))
    ));

    // 3. Valid entry rejected when MAC key mismatches or leader_node is not in allowed_replicas.
    let valid_v3 = nodes[0]
        .propose_and_apply(2, &auth_key, crate::VaultReplicationCommand::RotateSecret {
            id: id.clone(),
            envelope: env_v3,
            acl: None,
            actor: alloc::string::String::from("ops"),
            now_ms: 5_000,
        })
        .expect("propose v3");
    assert!(matches!(
        nodes[1].apply_entry(&valid_v3, &wrong_auth_key, &allowed_replicas),
        Err(crate::SecretError::Crypto(_))
    ));
    let empty_replicas = alloc::collections::BTreeSet::new();
    assert!(matches!(
        nodes[1].apply_entry(&valid_v3, &auth_key, &empty_replicas),
        Err(crate::SecretError::Unauthorized(_))
    ));

    // 4. Tampered entry digest rejected on follower.
    let mut bad_entry = valid_v3;
    bad_entry.entry_blake3 = alloc::string::String::from("0").repeat(64);
    assert!(matches!(
        nodes[1].apply_entry(&bad_entry, &auth_key, &allowed_replicas),
        Err(crate::SecretError::Crypto(_))
    ));

    // 5. Tampered snapshot root digest or wrong MAC rejected.
    let mut bad_snap = nodes[0].snapshot(&auth_key);
    assert!(matches!(
        nodes[1].install_snapshot(&bad_snap, &wrong_auth_key, &allowed_replicas),
        Err(crate::SecretError::Crypto(_))
    ));
    bad_snap.catalog_root_blake3 = alloc::string::String::from("f").repeat(64);
    assert!(matches!(
        nodes[1].install_snapshot(&bad_snap, &auth_key, &allowed_replicas),
        Err(crate::SecretError::Crypto(_))
    ));

    // 6. Snapshot regression rejected.
    let old_snap = nodes[2].snapshot(&auth_key); // at index 6 while nodes[0] is at index 7
    assert!(matches!(
        nodes[0].install_snapshot(&old_snap, &auth_key, &allowed_replicas),
        Err(crate::SecretError::Validation(_))
    ));
}

#[test]
fn ephemeral_leases_clock_expiry_gc_and_instant_machine_revocation() {
    let kek = crate::ClusterKek::from_bytes([0x6b; 32]);
    let mut catalog = crate::SecretCatalog::new();
    let id = crate::SecretId::parse("shared/db/token").expect("id");
    let mut acl = sample_acl(&["aspen1", "aspen2"], &["db.service"]);
    acl.max_lease_secs = 600;

    catalog
        .put_or_rotate(crate::PutSecretInput {
            id: id.clone(),
            envelope: seal_test(&kek, &id, 1, b"DB_TOKEN_V1", 7),
            acl,
            actor: "ops",
            now_ms: 10_000,
        })
        .expect("put");

    // Requesting TTL > acl.max_lease_secs fails closed.
    let too_long = crate::issue_lease(&mut catalog, &crate::IssueLeaseInput {
        id: &id,
        machine: "aspen1",
        unit: "db.service",
        requested_ttl_secs: Some(601),
        actor: "ops",
        now_ms: 10_000,
    });
    assert!(matches!(too_long, Err(crate::SecretError::Validation(_))));

    // Issue two leases: one for aspen1 (ttl 60s), one for aspen2 (ttl 300s).
    let lease_a1 = crate::issue_lease(&mut catalog, &crate::IssueLeaseInput {
        id: &id,
        machine: "aspen1",
        unit: "db.service",
        requested_ttl_secs: Some(60),
        actor: "ops",
        now_ms: 10_000,
    })
    .expect("issue lease aspen1");
    assert_eq!(lease_a1.expires_ms, 70_000);

    let lease_a2 = crate::issue_lease(&mut catalog, &crate::IssueLeaseInput {
        id: &id,
        machine: "aspen2",
        unit: "db.service",
        requested_ttl_secs: Some(300),
        actor: "ops",
        now_ms: 10_000,
    })
    .expect("issue lease aspen2");
    assert_eq!(lease_a2.expires_ms, 310_000);

    // Valid strictly before expires_ms, expired at expires_ms.
    assert!(crate::validate_lease(&catalog, &lease_a1.lease_id, "aspen1", "db.service", &id, 69_999).is_ok());
    assert!(matches!(
        crate::validate_lease(&catalog, &lease_a1.lease_id, "aspen1", "db.service", &id, 70_000),
        Err(crate::SecretError::Unauthorized(_))
    ));
    // Scope mismatch fails closed.
    assert!(matches!(
        crate::validate_lease(&catalog, &lease_a1.lease_id, "aspen2", "db.service", &id, 20_000),
        Err(crate::SecretError::Unauthorized(_))
    ));

    // GC at t=70_000 evicts lease_a1 while preserving lease_a2.
    assert_eq!(crate::gc_expired_leases(&mut catalog, 70_000), 1);
    assert!(catalog.get_lease(&lease_a1.lease_id).is_none());
    assert!(catalog.get_lease(&lease_a2.lease_id).is_some());

    // Revoking aspen2 IMMEDIATELY invalidates lease_a2 (even well before its expiry).
    catalog.revoke_machine("aspen2", "security", "compromised", 25_000).expect("revoke aspen2");
    assert!(matches!(
        crate::validate_lease(&catalog, &lease_a2.lease_id, "aspen2", "db.service", &id, 25_001),
        Err(crate::SecretError::MachineRevoked(_))
    ));
    assert!(catalog.get_lease(&lease_a2.lease_id).expect("stored").revoked);

    // Even after restoring aspen2, the pre-revocation lease remains permanently revoked!
    catalog.restore_machine("aspen2", "security", 30_000).expect("restore aspen2");
    assert!(matches!(
        crate::validate_lease(&catalog, &lease_a2.lease_id, "aspen2", "db.service", &id, 30_001),
        Err(crate::SecretError::Unauthorized(_))
    ));
}

#[test]
fn signed_reveal_receipts_and_secrets_due_for_rotation() {
    let kek = crate::ClusterKek::from_bytes([0x7c; 32]);
    let receipt_key = crate::RevealReceiptSigningKey::derive_from_kek(&kek);
    let wrong_key = crate::RevealReceiptSigningKey::from_bytes([0x11; 32]);
    assert_eq!(alloc::format!("{receipt_key:?}"), "RevealReceiptSigningKey([REDACTED])");

    let mut catalog = crate::SecretCatalog::new();
    let id = crate::SecretId::parse("shared/api/key").expect("id");
    let mut acl = sample_acl(&["aspen1"], &["api.service"]);
    acl.max_lease_secs = 120;

    catalog
        .put_or_rotate(crate::PutSecretInput {
            id: id.clone(),
            envelope: seal_test(&kek, &id, 1, b"API_KEY_SECRET_V1", 12),
            acl,
            actor: "ops",
            now_ms: 1_000,
        })
        .expect("put");

    let lease = crate::issue_lease(&mut catalog, &crate::IssueLeaseInput {
        id: &id,
        machine: "aspen1",
        unit: "api.service",
        requested_ttl_secs: Some(60),
        actor: "ops",
        now_ms: 1_000,
    })
    .expect("lease");

    let fetched = catalog
        .authorize_fetch_with_lease_and_signer(
            &crate::FetchAuthorizationInput {
                id: &id,
                machine: "aspen1",
                unit: "api.service",
                capability_token: None,
                capability_key: None,
                now_ms: 5_000,
            },
            Some(&lease.lease_id),
            Some(&receipt_key),
        )
        .expect("authorized fetch with lease");

    assert_eq!(fetched.reveal_receipt.lease_id.as_deref(), Some(lease.lease_id.as_str()));
    assert!(fetched.reveal_receipt.signature_blake3.is_some());
    assert!(crate::verify_reveal_receipt_signature(&receipt_key, &fetched.reveal_receipt).is_ok());
    assert!(crate::verify_reveal_receipt_signature(&wrong_key, &fetched.reveal_receipt).is_err());

    let mut tampered = fetched.reveal_receipt.clone();
    tampered.requester_machine = alloc::string::String::from("rogue");
    assert!(crate::verify_reveal_receipt_signature(&receipt_key, &tampered).is_err());

    // Denied fetch also records a signed deny receipt!
    let denied = catalog.authorize_fetch_with_lease_and_signer(
        &crate::FetchAuthorizationInput {
            id: &id,
            machine: "rogue",
            unit: "api.service",
            capability_token: None,
            capability_key: None,
            now_ms: 6_000,
        },
        None,
        Some(&receipt_key),
    );
    assert!(denied.is_err());
    let receipts = catalog.reveal_receipts(10);
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts[0].decision, crate::VaultRevealDecision::Pass);
    assert_eq!(receipts[1].decision, crate::VaultRevealDecision::Deny);
    assert!(crate::verify_reveal_receipt_signature(&receipt_key, &receipts[1]).is_ok());

    // Rotation due check: updated_ms = 1_000, max_lease_secs = 120 -> due at >= 121_000.
    assert!(crate::secrets_due_for_rotation(&catalog, None, 120_999).is_empty());
    let due = crate::secrets_due_for_rotation(&catalog, None, 121_000);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].current_version, 1);
    assert_eq!(due[0].next_version, 2);
}

#[test]
fn zero_plaintext_invariant_across_replication_logs_snapshots_deltas_and_debug() {
    let kek = crate::ClusterKek::from_bytes([0x8d; 32]);
    let auth_key = crate::VaultReplicationAuthKey::derive_from_kek(&kek);
    let secret_marker = "NEVER_LEAK_THIS_PLAINTEXT_SENTINEL_987654321";
    let id = crate::SecretId::parse("shared/payments/master").expect("id");
    let acl = sample_acl(&["aspen1", "aspen2"], &["payments.service"]);

    let mut state = crate::VaultReplicationState::new("aspen1").expect("state");
    let env = seal_test(&kek, &id, 1, secret_marker.as_bytes(), 42);
    let entry = state
        .propose_and_apply(1, &auth_key, crate::VaultReplicationCommand::PutSecret {
            id,
            envelope: env,
            acl,
            actor: alloc::string::String::from("ops"),
            now_ms: 50_000,
        })
        .expect("propose");

    let snap = state.snapshot(&auth_key);
    let delta_entries = state.build_peer_delta(0, None, &auth_key);
    let _ = state.compact_through(1).expect("compact");
    let delta_snap = state.build_peer_delta(0, None, &auth_key);

    let serialized_artifacts = [
        alloc::format!("{entry:?}"),
        alloc::format!("{snap:?}"),
        alloc::format!("{delta_entries:?}"),
        alloc::format!("{delta_snap:?}"),
        alloc::format!("{state:?}"),
        serde_json::to_string(&entry).expect("entry json"),
        serde_json::to_string(&snap).expect("snap json"),
        serde_json::to_string(&delta_entries).expect("delta entries json"),
        serde_json::to_string(&delta_snap).expect("delta snap json"),
        serde_json::to_string(&state).expect("state json"),
    ];
    for blob in serialized_artifacts {
        assert!(!blob.contains(secret_marker), "plaintext sentinel leaked into artifact: {blob}");
    }
}
