fn verify_env_trust_roots(ctx: super::super::SignedContext<'_>) -> super::super::TestResult {
    let super::super::SignedContext {
        state_str,
        candidate_gen,
        signer_pubkey,
    } = ctx;
    let args = [
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--now-unix",
        "2100",
        "--json",
    ];
    let env_allow = std::process::Command::new(super::super::molten_bin())
        .env("MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS", signer_pubkey)
        .args(args)
        .output()?;
    assert!(env_allow.status.success(), "env trust roots should allow");
    let empty_env_deny = std::process::Command::new(super::super::molten_bin())
        .env("MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS", "")
        .args(args)
        .output()?;
    assert!(!empty_env_deny.status.success(), "empty trust roots must fail closed");
    Ok(())
}

fn verify_table_and_untrusted(ctx: super::super::SignedContext<'_>) -> super::super::TestResult {
    let super::super::SignedContext {
        state_str,
        candidate_gen,
        signer_pubkey,
    } = ctx;
    let table_json = super::super::run_molten_json(
        &[
            "rising-tide",
            "matrix",
            "--state-root",
            state_str,
            "--expected-rev",
            "Aspen=ba34236e6",
            "--expected-gen",
            &format!("britton-desktop={candidate_gen}"),
            "--trusted-pubkey",
            signer_pubkey,
            "--now-unix",
            "2100",
            "--json",
        ],
        "matrix",
    )?;
    assert_eq!(table_json["rows"].as_array().ok_or("rows array")?.len(), 9);
    assert_eq!(table_json["columns"].as_array().ok_or("columns array")?.len(), 6);

    let wrong_key = ed25519_dalek::SigningKey::from_bytes(&[77u8; 32]);
    let wrong_pub_hex = molten::rising_tide::verifying_key_id(&wrong_key.verifying_key());
    let untrusted_json = super::super::run_molten_json(
        &[
            "rising-tide",
            "matrix",
            "--state-root",
            state_str,
            "--trusted-pubkey",
            &wrong_pub_hex,
            "--now-unix",
            "2100",
            "--json",
        ],
        "untrusted matrix",
    )?;
    assert!(!untrusted_json["rejected_receipts"].as_array().ok_or("rejected_receipts")?.is_empty());
    Ok(())
}

pub(super) fn verify_env_trust_and_table(ctx: super::super::SignedContext<'_>) -> super::super::TestResult {
    verify_env_trust_roots(ctx)?;
    verify_table_and_untrusted(ctx)
}
