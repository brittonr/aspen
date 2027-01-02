pub(super) fn verify_directory_and_key_symlinks(root: &std::path::Path, candidate_gen: &str) -> super::TestResult {
    let sym_receipts_root = root.join("sym-receipts");
    let sym_receipts_dir = sym_receipts_root.join("rising-tide").join("receipts");
    std::fs::create_dir_all(&sym_receipts_dir)?;
    let decoy = root.join("decoy.json");
    std::fs::write(&decoy, b"{}")?;
    rustix::fs::symlink(&decoy, sym_receipts_dir.join("link.json"))?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "matrix",
            "--state-root",
            super::utf8_str(&sym_receipts_root)?,
            "--json",
        ],
        "symlink inside receipts/ must fail closed",
    )?;

    let sym_sched_root = root.join("sym-schedules");
    let sym_sched_dir = sym_sched_root.join("rising-tide").join("schedules");
    std::fs::create_dir_all(&sym_sched_dir)?;
    rustix::fs::symlink(&decoy, sym_sched_dir.join("link.json"))?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "schedule-due",
            "--state-root",
            super::utf8_str(&sym_sched_root)?,
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--now-unix",
            "200",
        ],
        "symlink inside schedules/ must fail closed",
    )?;
    debug_assert!(decoy.is_file());
    debug_assert!(sym_sched_dir.is_dir());
    verify_key_symlink(root, candidate_gen)
}

fn verify_key_symlink(root: &std::path::Path, candidate_gen: &str) -> super::TestResult {
    let sym_key_root = root.join("sym-key");
    std::fs::create_dir_all(&sym_key_root)?;
    let real_key = root.join("real.key");
    std::fs::write(&real_key, [0x33u8; 32])?;
    rustix::fs::symlink(&real_key, sym_key_root.join("source-trust-signing.key"))?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            super::utf8_str(&sym_key_root)?,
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
            "symlink key test",
        ],
        "symlink source-trust-signing.key must fail closed",
    )?;
    debug_assert!(real_key.is_file());
    debug_assert!(!candidate_gen.is_empty());
    Ok(())
}

pub(super) fn verify_lock_symlink_and_state_traversal(
    root: &std::path::Path,
    candidate_gen: &str,
) -> super::TestResult {
    let sym_lock_root = root.join("sym-lock");
    let sym_lock_sched_dir = sym_lock_root.join("rising-tide").join("schedules");
    std::fs::create_dir_all(&sym_lock_sched_dir)?;
    let lock_target = root.join("lock-target");
    std::fs::write(&lock_target, b"")?;
    rustix::fs::symlink(&lock_target, sym_lock_sched_dir.join(".claim.lock"))?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "schedule-set",
            "--state-root",
            super::utf8_str(&sym_lock_root)?,
            "--schedule-id",
            "safe-sched",
            "--profile",
            "p",
            "--interval-secs",
            "600",
        ],
        "symlink .claim.lock must fail closed",
    )?;

    let traversal_root = format!("{}/../escape-state", super::utf8_str(root)?);
    super::assert_molten_denied(
        &["rising-tide", "matrix", "--state-root", &traversal_root, "--json"],
        "`..` traversal in state-root must fail closed",
    )?;

    let missing_prefix_traversal = format!("{}/missing/../escape-state", super::utf8_str(root)?);
    super::assert_molten_denied(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            &missing_prefix_traversal,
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
            "nonexistent prefix traversal test",
        ],
        "nonexistent prefix before `..` in state-root must fail closed",
    )?;
    assert!(!root.join("missing").exists(), "rejected traversal path must not create missing dir");
    assert!(!root.join("escape-state").exists(), "rejected traversal path must not create escape-state dir");
    Ok(())
}
