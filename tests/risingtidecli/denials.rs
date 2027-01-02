fn emit_supersede_verified(ctx: super::CandidateContext<'_>) -> super::TestResult<String> {
    let super::CandidateContext {
        state_str: supersede_str,
        candidate_gen,
    } = ctx;
    let old_ok_json = super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            supersede_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "verified",
            "--non-claim",
            "initial pass",
            "--ttl-secs",
            "3600",
            "--recorded-at-unix",
            "1000",
            "--json",
        ],
        "emit old ok",
    )?;
    let supersede_pubkey =
        old_ok_json["receipt"]["signer_key_id"].as_str().ok_or("supersede signer_key_id")?.to_owned();

    let _ = super::run_molten_json(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            supersede_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            &supersede_pubkey,
            "--now-unix",
            "1200",
            "--json",
        ],
        "allow before fail",
    )?;
    debug_assert!(!supersede_pubkey.is_empty());
    debug_assert!(!candidate_gen.is_empty());
    Ok(supersede_pubkey)
}

fn verify_superseding_failure(ctx: super::CandidateContext<'_>) -> super::TestResult {
    let super::CandidateContext {
        state_str: supersede_str,
        candidate_gen,
    } = ctx;
    let supersede_pubkey = emit_supersede_verified(ctx)?;
    let _ = super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            supersede_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "failed",
            "--non-claim",
            "regression detected on rerun",
            "--ttl-secs",
            "3600",
            "--recorded-at-unix",
            "1100",
            "--json",
        ],
        "emit newer fail",
    )?;

    let deny_json = super::run_molten_denied_json(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            supersede_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            &supersede_pubkey,
            "--now-unix",
            "1200",
            "--json",
        ],
        "newer Failed receipt must supersede older Verified receipt",
    )?;
    assert_eq!(deny_json["allowed"], serde_json::json!(false));
    assert_eq!(deny_json["decision"], serde_json::json!("deny"));
    Ok(())
}

fn verify_future_break_glass_and_schedule_stem(
    root: &std::path::Path,
    ctx: super::CandidateContext<'_>,
) -> super::TestResult {
    let bg_key = ed25519_dalek::SigningKey::from_bytes(&[88u8; 32]);
    let bg_pubkey = molten::rising_tide::verifying_key_id(&bg_key.verifying_key());
    let mut future_bg = molten::rising_tide::HardwareBreakGlass {
        schema: String::from(molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: ctx.candidate_gen.to_owned(),
        approver_kind: String::from("iphone-secure-enclave-faceid"),
        reason: String::from("future-dated approval"),
        non_claims: vec![String::from("not yet active")],
        issued_at_unix_secs: 5000,
        expires_at_unix_secs: 6000,
        signer_key_id: String::new(),
        signature_hex: String::new(),
    };
    future_bg.sign_with_key(&bg_key)?;
    let future_bg_path = root.join("future-bg.json");
    std::fs::write(&future_bg_path, serde_json::to_vec_pretty(&future_bg)?)?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            ctx.state_str,
            "--candidate-gen",
            ctx.candidate_gen,
            "--require",
            "fresh_physical_host",
            "--trusted-pubkey",
            &bg_pubkey,
            "--break-glass",
            super::utf8_str(&future_bg_path)?,
            "--now-unix",
            "1200",
            "--json",
        ],
        "future-dated break-glass must fail closed",
    )?;
    debug_assert!(future_bg_path.is_file());
    debug_assert!(!bg_pubkey.is_empty());
    verify_schedule_stem_mismatch(root)
}

fn verify_schedule_stem_mismatch(root: &std::path::Path) -> super::TestResult {
    let sched_mismatch_root = root.join("sched-mismatch");
    let sched_dir = sched_mismatch_root.join("rising-tide").join("schedules");
    std::fs::create_dir_all(&sched_dir)?;
    let mismatched_schedule = molten::rising_tide::RisingTideSchedule {
        schema: String::from(molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA),
        schedule_id: String::from("b"),
        profile: String::from("p"),
        required_verify_kvm: false,
        required_arch: None,
        interval_secs: 600,
        generation_fence: 1,
        next_due_unix_secs: 100,
        last_claimed_by: None,
        last_receipt_blake3: None,
    };
    std::fs::write(sched_dir.join("a.json"), serde_json::to_vec_pretty(&mismatched_schedule)?)?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "schedule-due",
            "--state-root",
            super::utf8_str(&sched_mismatch_root)?,
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--now-unix",
            "200",
            "--json",
        ],
        "mismatched schedule filename stem must fail closed",
    )?;
    debug_assert_ne!(mismatched_schedule.schedule_id, "a");
    debug_assert!(sched_dir.join("a.json").is_file());
    Ok(())
}

#[test]
fn cli_rejects_symlinks_traversal_schedule_stem_mismatch_superseding_failure_and_future_break_glass()
-> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let candidate_gen = super::gen_hex("gen-hardening-regression");
    let supersede_root = tmp.path().join("supersede-state");
    let supersede_str = super::utf8_str(&supersede_root)?;

    let ctx = super::CandidateContext {
        state_str: supersede_str,
        candidate_gen: &candidate_gen,
    };
    verify_superseding_failure(ctx)?;
    verify_future_break_glass_and_schedule_stem(tmp.path(), ctx)?;
    super::paths::verify_directory_and_key_symlinks(tmp.path(), &candidate_gen)?;
    super::paths::verify_lock_symlink_and_state_traversal(tmp.path(), &candidate_gen)
}
