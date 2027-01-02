fn write_signed_break_glass(
    tmp_path: &std::path::Path,
    candidate_gen: &str,
) -> super::TestResult<(String, std::path::PathBuf)> {
    let bg_key = ed25519_dalek::SigningKey::from_bytes(&[55u8; 32]);
    let bg_pubkey = molten::rising_tide::verifying_key_id(&bg_key.verifying_key());
    let mut bg = molten::rising_tide::HardwareBreakGlass {
        schema: String::from(molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: candidate_gen.to_owned(),
        approver_kind: String::from("iphone-secure-enclave-faceid"),
        reason: String::from("operator hardware approval for emergency rollout"),
        non_claims: vec![String::from(
            "ChaosControl VM receipt tampered; operator audited manually",
        )],
        issued_at_unix_secs: 2000,
        expires_at_unix_secs: 3000,
        signer_key_id: String::new(),
        signature_hex: String::new(),
    };
    bg.sign_with_key(&bg_key)?;
    let bg_path = tmp_path.join("break-glass.json");
    std::fs::write(&bg_path, serde_json::to_vec_pretty(&bg)?)?;
    debug_assert!(!bg_pubkey.is_empty());
    debug_assert!(bg_path.is_file());
    Ok((bg_pubkey, bg_path))
}

pub(super) fn verify_tampered_receipt_denied(
    vm_receipt_file: &std::path::Path,
    ctx: super::SignedContext<'_>,
) -> super::TestResult {
    let super::SignedContext {
        state_str,
        candidate_gen,
        signer_pubkey,
    } = ctx;
    let (mut tampered_receipt, _) =
        molten::rising_tide::decode_rising_tide_receipt_envelope(&std::fs::read(vm_receipt_file)?)?;
    tampered_receipt.git_rev = String::from("tampered-sha");
    let resealed = molten::rising_tide::encode_rising_tide_receipt_envelope(&tampered_receipt)?;
    std::fs::write(vm_receipt_file, resealed.canonical_bytes())?;

    let tampered_verdict = super::run_molten_denied_json(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--trusted-pubkey",
            signer_pubkey,
            "--now-unix",
            "2100",
            "--json",
        ],
        "tampered receipt must deny promotion",
    )?;
    assert_eq!(tampered_verdict["allowed"], serde_json::json!(false));
    assert!(
        tampered_verdict["rejected_receipts"]
            .as_array()
            .ok_or("rejected_receipts")?
            .iter()
            .any(|item| item["reason"] == serde_json::json!("tampered_content_hash"))
    );
    Ok(())
}

pub(super) fn verify_break_glass_flow(tmp_path: &std::path::Path, ctx: super::SignedContext<'_>) -> super::TestResult {
    let super::SignedContext {
        state_str,
        candidate_gen,
        signer_pubkey,
    } = ctx;
    let stale_gen = super::gen_hex("fleet-gen-stale");
    let (bg_pubkey, bg_path) = write_signed_break_glass(tmp_path, candidate_gen)?;
    let bg_str = super::utf8_str(&bg_path)?;

    super::assert_molten_denied(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--trusted-pubkey",
            signer_pubkey,
            "--break-glass",
            bg_str,
            "--now-unix",
            "2100",
            "--json",
        ],
        "untrusted break-glass signer must fail closed",
    )?;

    let bg_verdict = super::run_molten_json(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--trusted-pubkey",
            &bg_pubkey,
            "--break-glass",
            bg_str,
            "--now-unix",
            "2100",
            "--json",
        ],
        "valid break-glass should allow",
    )?;
    assert_eq!(bg_verdict["decision"], serde_json::json!("allow_with_break_glass"));
    assert_eq!(bg_verdict["break_glass_used"], serde_json::json!(true));

    super::assert_molten_denied(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            &stale_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--trusted-pubkey",
            &bg_pubkey,
            "--break-glass",
            bg_str,
            "--now-unix",
            "2100",
            "--json",
        ],
        "break-glass replay on wrong gen must deny",
    )
}
