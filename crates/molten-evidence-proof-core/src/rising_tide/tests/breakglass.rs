use super::*;

#[test]
fn hardware_break_glass_requires_valid_signature_non_claims_and_approver_kind() {
    let bg_key = test_signing_key(21);
    let trusted = [bg_key.verifying_key()];
    let generation = test_gen_hex("emergency-gen");
    let expected_revs = alloc::collections::BTreeMap::new();
    let required = [RisingTideProvenanceClass::CrossHostLive];

    // Valid break-glass with iphone-secure-enclave-faceid passes.
    let mut valid_bg = HardwareBreakGlass {
        schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: generation.clone(),
        approver_kind: alloc::string::String::from("iphone-secure-enclave-faceid"),
        reason: alloc::string::String::from("emergency security patch during peer maintenance"),
        non_claims: alloc::vec![alloc::string::String::from("cross-host live quorum not yet re-run")],
        issued_at_unix_secs: 1000,
        expires_at_unix_secs: 2000,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    valid_bg.sign_with_key(&bg_key).expect("sign break-glass");

    // Self-signed break-glass with empty or mismatched trusted_pubkeys MUST fail closed!
    assert!(matches!(valid_bg.verify(&generation, 1500, &[]), Err(RisingTideError::EmptyTrustedKeyset)));
    let attacker_key = test_signing_key(77);
    let mut self_signed_bg = valid_bg.clone();
    self_signed_bg.sign_with_key(&attacker_key).expect("sign attacker break-glass");
    assert!(matches!(
        self_signed_bg.verify(&generation, 1500, &trusted),
        Err(RisingTideError::UntrustedSigner(_))
    ));
    let eval_bg = |gen_hex: &str, now_secs: u64, bg: HardwareBreakGlass, keys: &[ed25519_dalek::VerifyingKey]| {
        evaluate_world_promotion(PromotionEvalInput {
            candidate_gen: gen_hex,
            expected_repo_revs: &expected_revs,
            required_classes: &required,
            receipts: &[],
            now_unix_secs: now_secs,
            hardware_break_glass: Some(bg),
            trusted_pubkeys: keys,
        })
    };
    let deny_empty_bg = eval_bg(&generation, 1500, valid_bg.clone(), &[]);
    assert!(!deny_empty_bg.allowed);
    let deny_untrusted_bg = eval_bg(&generation, 1500, self_signed_bg, &trusted);
    assert!(!deny_untrusted_bg.allowed);

    let allowed = eval_bg(&generation, 1500, valid_bg.clone(), &trusted);
    assert!(allowed.allowed);
    assert_eq!(allowed.decision, PromotionDecision::AllowWithBreakGlass);
    assert!(allowed.break_glass_used);
    assert_eq!(allowed.break_glass_approver_kind.as_deref(), Some("iphone-secure-enclave-faceid"));

    // Valid break-glass with yubikey-piv also passes.
    let mut yubikey_bg = valid_bg.clone();
    yubikey_bg.approver_kind = alloc::string::String::from("yubikey-piv");
    yubikey_bg.sign_with_key(&bg_key).expect("sign yubikey break-glass");
    let allowed_yk = eval_bg(&generation, 1500, yubikey_bg, &trusted);
    assert!(allowed_yk.allowed);
    assert_eq!(allowed_yk.break_glass_approver_kind.as_deref(), Some("yubikey-piv"));

    // Empty non_claims is rejected.
    let mut no_nc = valid_bg.clone();
    no_nc.non_claims.clear();
    let deny_no_nc = eval_bg(&generation, 1500, no_nc, &trusted);
    assert!(!deny_no_nc.allowed);

    // Blank non_claims entry is rejected.
    let mut blank_nc = valid_bg.clone();
    blank_nc.non_claims = alloc::vec![alloc::string::String::from("   ")];
    let deny_blank_nc = eval_bg(&generation, 1500, blank_nc, &trusted);
    assert!(!deny_blank_nc.allowed);

    // Unapproved software approver_kind is rejected.
    let mut soft_bg = valid_bg.clone();
    soft_bg.approver_kind = alloc::string::String::from("software-ci-bot");
    let deny_soft = eval_bg(&generation, 1500, soft_bg, &trusted);
    assert!(!deny_soft.allowed);

    // Wrong candidate generation is rejected (anti-replay across generations).
    let other_gen = test_gen_hex("other-gen");
    let deny_replay = eval_bg(&other_gen, 1500, valid_bg.clone(), &trusted);
    assert!(!deny_replay.allowed);

    // Expired break-glass is rejected.
    let deny_expired = eval_bg(&generation, 2001, valid_bg.clone(), &trusted);
    assert!(!deny_expired.allowed);

    // Tampered signature is rejected.
    let mut bad_sig = valid_bg;
    bad_sig.reason = alloc::string::String::from("tampered reason");
    let deny_sig = eval_bg(&generation, 1500, bad_sig, &trusted);
    assert!(!deny_sig.allowed);
}

#[test]
fn hardware_break_glass_rejects_future_dated_token() {
    let bg_key = test_signing_key(62);
    let trusted = [bg_key.verifying_key()];
    let generation = test_gen_hex("future-bg-gen");
    let expected_revs = alloc::collections::BTreeMap::new();
    let required = [RisingTideProvenanceClass::CrossHostLive];

    let mut future_bg = HardwareBreakGlass {
        schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: generation.clone(),
        approver_kind: alloc::string::String::from("yubikey-piv"),
        reason: alloc::string::String::from("scheduled emergency window"),
        non_claims: alloc::vec![alloc::string::String::from("not yet valid")],
        issued_at_unix_secs: 2000,
        expires_at_unix_secs: 3000,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    future_bg.sign_with_key(&bg_key).expect("sign future break-glass");

    // now_unix_secs < issued_at_unix_secs -> rejected fail-closed.
    let deny_future = evaluate_world_promotion(PromotionEvalInput {
        candidate_gen: &generation,
        expected_repo_revs: &expected_revs,
        required_classes: &required,
        receipts: &[],
        now_unix_secs: 1999,
        hardware_break_glass: Some(future_bg.clone()),
        trusted_pubkeys: &trusted,
    });
    assert!(!deny_future.allowed);
    assert_eq!(deny_future.decision, PromotionDecision::Deny);
    assert!(deny_future.reasons.iter().any(|reason| reason.contains("not yet valid")));

    // At exact issued_at_unix_secs -> allowed.
    let allow_at_issue = evaluate_world_promotion(PromotionEvalInput {
        candidate_gen: &generation,
        expected_repo_revs: &expected_revs,
        required_classes: &required,
        receipts: &[],
        now_unix_secs: 2000,
        hardware_break_glass: Some(future_bg),
        trusted_pubkeys: &trusted,
    });
    assert!(allow_at_issue.allowed);
    assert_eq!(allow_at_issue.decision, PromotionDecision::AllowWithBreakGlass);
}
