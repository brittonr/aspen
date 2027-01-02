fn verify_dir_symlink_blocks(root: &std::path::Path, valid_digest: &str) -> super::TestResult {
    let sym_leases_root = root.join("sym-leases");
    let sym_leases_dir = sym_leases_root.join("mantle-coord").join("leases");
    std::fs::create_dir_all(&sym_leases_dir)?;
    let decoy = root.join("decoy.json");
    std::fs::write(&decoy, b"{}")?;
    rustix::fs::symlink(&decoy, sym_leases_dir.join("evil.json"))?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            super::utf8_str(&sym_leases_root)?,
            "--host",
            "aspen1",
            "--plan-digest",
            valid_digest,
            "--evict",
            "/nix/store/ok",
            "--now-ms",
            "1000",
            "--json",
        ],
        "symlink inside leases/ must fail closed",
    )?;

    let sym_replays_root = root.join("sym-replays");
    let sym_replays_dir = sym_replays_root.join("mantle-coord").join("replays");
    std::fs::create_dir_all(&sym_replays_dir)?;
    rustix::fs::symlink(&decoy, sym_replays_dir.join("evil.json"))?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "replay-list",
            "--state-root",
            super::utf8_str(&sym_replays_root)?,
            "--json",
        ],
        "symlink inside replays/ must fail closed",
    )?;
    debug_assert!(decoy.is_file());
    debug_assert!(sym_replays_dir.is_dir());
    Ok(())
}

fn verify_lock_and_root_symlink_blocks(root: &std::path::Path) -> super::TestResult {
    let sym_lock_root = root.join("sym-lock");
    let sym_lock_dir = sym_lock_root.join("mantle-coord");
    std::fs::create_dir_all(&sym_lock_dir)?;
    let lock_target = root.join("lock-target");
    std::fs::write(&lock_target, b"")?;
    rustix::fs::symlink(&lock_target, sym_lock_dir.join(".coord.lock"))?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "lease-pin",
            "--state-root",
            super::utf8_str(&sym_lock_root)?,
            "--lease-id",
            "safe-lease",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "5000",
        ],
        "symlink .coord.lock must fail closed",
    )?;

    let real_state = root.join("real-state");
    std::fs::create_dir_all(&real_state)?;
    let symlink_state = root.join("symlink-state");
    rustix::fs::symlink(&real_state, &symlink_state)?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "lease-pin",
            "--state-root",
            super::utf8_str(&symlink_state)?,
            "--lease-id",
            "safe-lease",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "5000",
        ],
        "symlink state-root must fail closed",
    )?;
    debug_assert!(lock_target.is_file());
    debug_assert!(real_state.is_dir());
    Ok(())
}

fn verify_state_root_traversal_block(root: &std::path::Path) -> super::TestResult {
    let missing_prefix_traversal = format!("{}/missing/../escape-state", super::utf8_str(root)?);
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "lease-pin",
            "--state-root",
            &missing_prefix_traversal,
            "--lease-id",
            "safe-lease",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "5000",
        ],
        "missing/../ traversal in state-root must fail closed",
    )?;
    assert!(!root.join("missing").exists(), "rejected traversal path must not create missing dir");
    assert!(!root.join("escape-state").exists(), "rejected traversal path must not create escape-state dir");
    Ok(())
}

fn verify_argument_traversal_blocks(root: &std::path::Path, valid_digest: &str) -> super::TestResult {
    let clean_root = root.join("clean-state");
    let clean_str = super::utf8_str(&clean_root)?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "lease-pin",
            "--state-root",
            clean_str,
            "--lease-id",
            "../escape",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "5000",
        ],
        "traversal lease-id must fail closed",
    )?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "replay-record",
            "--state-root",
            clean_str,
            "--replay-id",
            "../escape",
            "--schema",
            "aspen.mantle.flake-replay-index-entry.v1",
            "--host",
            "aspen1",
            "--repo",
            "repo",
            "--rev",
            "abc123",
            "--target",
            ".#ci",
            "--bundle-blake3",
            valid_digest,
            "--ticket",
            "blob1234",
            "--now-ms",
            "1000",
        ],
        "traversal replay-id must fail closed",
    )?;
    debug_assert!(!clean_str.is_empty());
    debug_assert!(!valid_digest.is_empty());
    verify_evict_traversal_block(&clean_root, valid_digest)
}

fn verify_evict_traversal_block(clean_root: &std::path::Path, valid_digest: &str) -> super::TestResult {
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            super::utf8_str(clean_root)?,
            "--host",
            "aspen1",
            "--plan-digest",
            valid_digest,
            "--evict",
            "/nix/store/../etc/passwd",
            "--now-ms",
            "1000",
            "--json",
        ],
        "traversal evict path must fail closed",
    )
}

fn verify_stem_mismatch_block(root: &std::path::Path, valid_digest: &str) -> super::TestResult {
    let mismatch_root = root.join("lease-mismatch");
    let leases_dir = mismatch_root.join("mantle-coord").join("leases");
    std::fs::create_dir_all(&leases_dir)?;
    let bad_stem_lease = molten::mantle_coord::MantleGcLease {
        schema: String::from(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA),
        lease_id: String::from("b"),
        host: String::from("aspen1"),
        pinned_store_paths: vec![String::from("/nix/store/aaa")],
        created_at_ms: 1000,
        expires_at_ms: 5000,
    };
    let bad_stem_env = molten::mantle_coord::encode_gc_lease_envelope(&bad_stem_lease)?;
    std::fs::write(leases_dir.join("a.preserves"), bad_stem_env.canonical_bytes())?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            super::utf8_str(&mismatch_root)?,
            "--host",
            "aspen1",
            "--plan-digest",
            valid_digest,
            "--evict",
            "/nix/store/zzz",
            "--now-ms",
            "2000",
            "--json",
        ],
        "mismatched lease filename stem must fail closed",
    )?;
    debug_assert_ne!(bad_stem_lease.lease_id, "a");
    debug_assert!(leases_dir.join("a.preserves").is_file());
    Ok(())
}

#[test]
fn cli_rejects_symlinks_traversal_stem_mismatch_and_invalid_inputs() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let valid_digest = super::hex_digest("valid-digest");

    verify_dir_symlink_blocks(tmp.path(), &valid_digest)?;
    verify_lock_and_root_symlink_blocks(tmp.path())?;
    verify_state_root_traversal_block(tmp.path())?;
    verify_argument_traversal_blocks(tmp.path(), &valid_digest)?;
    verify_stem_mismatch_block(tmp.path(), &valid_digest)
}
