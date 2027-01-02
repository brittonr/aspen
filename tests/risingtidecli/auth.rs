struct SigningKeyCheck<'a> {
    tmp_path: &'a std::path::Path,
    state_root: &'a std::path::Path,
    state_str: &'a str,
    candidate_gen: &'a str,
}

fn verify_signing_key_handling(check: SigningKeyCheck<'_>) -> super::TestResult {
    let bad_key_path = check.tmp_path.join("bad.key");
    std::fs::write(&bad_key_path, b"too-short")?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            check.state_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            check.candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "verified",
            "--non-claim",
            "single node",
            "--signing-key",
            super::utf8_str(&bad_key_path)?,
        ],
        "corrupt signing key must fail closed",
    )?;
    assert!(!check.state_root.join("rising-tide").join("receipts").exists());

    let seed = [0x42u8; 32];
    let expected_key = ed25519_dalek::SigningKey::from_bytes(&seed);
    let expected_pubkey = molten::rising_tide::verifying_key_id(&expected_key.verifying_key());
    let hex_key_path = check.tmp_path.join("explicit.hex.key");
    std::fs::write(&hex_key_path, format!("{}\n", hex::encode(seed)))?;
    let emit_json = super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            check.state_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            check.candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "verified",
            "--non-claim",
            "explicit key test",
            "--signing-key",
            super::utf8_str(&hex_key_path)?,
            "--json",
        ],
        "explicit key emit",
    )?;
    assert_eq!(emit_json["receipt"]["signer_key_id"].as_str(), Some(expected_pubkey.as_str()));
    Ok(())
}

fn verify_schedule_traversal_and_dev_kvm(state_str: &str) -> super::TestResult {
    super::assert_molten_denied(
        &[
            "rising-tide",
            "schedule-set",
            "--state-root",
            state_str,
            "--schedule-id",
            "../escape",
            "--profile",
            "evil",
            "--interval-secs",
            "60",
        ],
        "schedule-id traversal must fail closed",
    )?;

    let _ = super::run_molten_json(
        &[
            "rising-tide",
            "schedule-set",
            "--state-root",
            state_str,
            "--schedule-id",
            "kvm-only",
            "--profile",
            "chaos-vm",
            "--interval-secs",
            "600",
            "--require-verify-kvm",
            "--next-due-unix",
            "100",
            "--json",
        ],
        "schedule-set kvm-only",
    )?;

    let parsed = super::run_molten_json(
        &[
            "rising-tide",
            "schedule-due",
            "--state-root",
            state_str,
            "--host",
            "aspen-no-dev-kvm",
            "--arch",
            "x86_64-linux",
            "--verify-kvm",
            "--now-unix",
            "200",
            "--claim",
            "--json",
        ],
        "schedule-due missing dev kvm",
    )?;
    assert_eq!(parsed["evaluation"]["due"].as_array().ok_or("due")?.len(), 0);
    assert_eq!(parsed["evaluation"]["skipped"][0]["reason"], serde_json::json!("dev_kvm_absent"));
    Ok(())
}

#[test]
fn cli_fail_closed_signing_key_schedule_traversal_and_dev_kvm_check() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let state_root = tmp.path().join("state");
    let state_str = super::utf8_str(&state_root)?;
    let candidate_gen = super::gen_hex("gen-fail-closed");

    verify_signing_key_handling(SigningKeyCheck {
        tmp_path: tmp.path(),
        state_root: &state_root,
        state_str,
        candidate_gen: &candidate_gen,
    })?;
    verify_schedule_traversal_and_dev_kvm(state_str)
}
