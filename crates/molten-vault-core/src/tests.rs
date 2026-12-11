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
