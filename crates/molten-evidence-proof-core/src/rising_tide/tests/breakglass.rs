use super::*;

fn sample_break_glass(generation: &str, key: &ed25519_dalek::SigningKey) -> HardwareBreakGlass {
    let mut bg = HardwareBreakGlass {
        schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: alloc::string::String::from(generation),
        approver_kind: alloc::string::String::from("iphone-secure-enclave-faceid"),
        reason: alloc::string::String::from("emergency security patch during peer maintenance"),
        non_claims: alloc::vec![alloc::string::String::from("cross-host live quorum not yet re-run")],
        issued_at_unix_secs: 1000,
        expires_at_unix_secs: 2000,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    bg.sign_with_key(key).expect("sign break-glass");
    bg
}

fn eval_with_bg(
    gen_hex: &str,
    now_secs: u64,
    bg: HardwareBreakGlass,
    keys: &[ed25519_dalek::VerifyingKey],
) -> RisingTidePromotionVerdict {
    let expected_revs = alloc::collections::BTreeMap::new();
    let required = [RisingTideProvenanceClass::CrossHostLive];
    evaluate_world_promotion(PromotionEvalInput {
        candidate_gen: gen_hex,
        expected_repo_revs: &expected_revs,
        required_classes: &required,
        receipts: &[],
        now_unix_secs: now_secs,
        hardware_break_glass: Some(bg),
        trusted_pubkeys: keys,
    })
}

fn assert_invalid_break_glass_denied(
    generation: &str,
    valid_bg: &HardwareBreakGlass,
    trusted: &[ed25519_dalek::VerifyingKey],
) {
    let mut no_nc = valid_bg.clone();
    no_nc.non_claims.clear();
    assert!(!eval_with_bg(generation, 1500, no_nc, trusted).allowed);

    let mut blank_nc = valid_bg.clone();
    blank_nc.non_claims = alloc::vec![alloc::string::String::from("   ")];
    assert!(!eval_with_bg(generation, 1500, blank_nc, trusted).allowed);

    let mut soft_bg = valid_bg.clone();
    soft_bg.approver_kind = alloc::string::String::from("software-ci-bot");
    assert!(!eval_with_bg(generation, 1500, soft_bg, trusted).allowed);

    let other_gen = test_gen_hex("other-gen");
    assert!(!eval_with_bg(&other_gen, 1500, valid_bg.clone(), trusted).allowed);
    assert!(!eval_with_bg(generation, 2001, valid_bg.clone(), trusted).allowed);

    let mut bad_sig = valid_bg.clone();
    bad_sig.reason = alloc::string::String::from("tampered reason");
    assert!(!eval_with_bg(generation, 1500, bad_sig, trusted).allowed);
}

#[test]
fn hardware_break_glass_requires_valid_signature_non_claims_and_approver_kind() {
    let bg_key = test_signing_key(21);
    let trusted = [bg_key.verifying_key()];
    let generation = test_gen_hex("emergency-gen");
    let valid_bg = sample_break_glass(&generation, &bg_key);

    assert!(matches!(valid_bg.verify(&generation, 1500, &[]), Err(RisingTideError::EmptyTrustedKeyset)));
    let attacker_key = test_signing_key(77);
    let mut self_signed_bg = valid_bg.clone();
    self_signed_bg.sign_with_key(&attacker_key).expect("sign attacker break-glass");
    assert!(matches!(
        self_signed_bg.verify(&generation, 1500, &trusted),
        Err(RisingTideError::UntrustedSigner(_))
    ));
    assert!(!eval_with_bg(&generation, 1500, valid_bg.clone(), &[]).allowed);
    assert!(!eval_with_bg(&generation, 1500, self_signed_bg, &trusted).allowed);

    let allowed = eval_with_bg(&generation, 1500, valid_bg.clone(), &trusted);
    assert!(allowed.allowed);
    assert_eq!(allowed.decision, PromotionDecision::AllowWithBreakGlass);
    assert!(allowed.break_glass_used);
    assert_eq!(allowed.break_glass_approver_kind.as_deref(), Some("iphone-secure-enclave-faceid"));

    let mut yubikey_bg = valid_bg.clone();
    yubikey_bg.approver_kind = alloc::string::String::from("yubikey-piv");
    yubikey_bg.sign_with_key(&bg_key).expect("sign yubikey break-glass");
    let allowed_yk = eval_with_bg(&generation, 1500, yubikey_bg, &trusted);
    assert!(allowed_yk.allowed);
    assert_eq!(allowed_yk.break_glass_approver_kind.as_deref(), Some("yubikey-piv"));

    assert_invalid_break_glass_denied(&generation, &valid_bg, &trusted);
}

#[test]
fn hardware_break_glass_rejects_future_dated_token() {
    let bg_key = test_signing_key(62);
    let trusted = [bg_key.verifying_key()];
    let generation = test_gen_hex("future-bg-gen");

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

    let deny_future = eval_with_bg(&generation, 1999, future_bg.clone(), &trusted);
    assert!(!deny_future.allowed);
    assert_eq!(deny_future.decision, PromotionDecision::Deny);
    assert!(deny_future.reasons.iter().any(|reason| reason.contains("not yet valid")));

    let allow_at_issue = eval_with_bg(&generation, 2000, future_bg, &trusted);
    assert!(allow_at_issue.allowed);
    assert_eq!(allow_at_issue.decision, PromotionDecision::AllowWithBreakGlass);
}
