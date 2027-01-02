struct PlanPair<'a> {
    first: &'a str,
    second: &'a str,
}

struct PlanDigest<'a>(&'a str);

fn verify_stale_fence_rejection(state_str: &str, plans: PlanPair<'_>) -> super::TestResult {
    let PlanPair {
        first: plan_1,
        second: plan_2,
    } = plans;
    for (digest, now_ms) in [(plan_1, "1000"), (plan_2, "2000")] {
        let _ = super::run_molten_json(
            &[
                "mantle-coord",
                "gc-plan-check",
                "--state-root",
                state_str,
                "--host",
                "aspen1",
                "--plan-digest",
                digest,
                "--evict",
                "/nix/store/zzz-reclaimable",
                "--now-ms",
                now_ms,
                "--claim",
                "--json",
            ],
            "claim",
        )?;
    }

    let stale_fence = super::try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "aspen1",
        "--plan-digest",
        plan_2,
        "--evict",
        "/nix/store/zzz-reclaimable",
        "--now-ms",
        "3000",
        "--generation-fence",
        "1",
        "--claim",
        "--json",
    ])?;
    assert!(!stale_fence.status.success(), "stale generation fence must fail closed");
    let stale_stderr = String::from_utf8_lossy(&stale_fence.stderr);
    assert!(
        stale_stderr.contains("generation_fence 1 is stale"),
        "expected stale generation fence diagnostic, got: {stale_stderr}"
    );
    assert!(
        stale_stderr.contains("required >= 2"),
        "expected required generation fence bound in diagnostic, got: {stale_stderr}"
    );
    Ok(())
}

fn verify_mutated_lease_rejection(
    state_root: &std::path::Path,
    state_str: &str,
    plan_2: PlanDigest<'_>,
) -> super::TestResult {
    let plan_2 = plan_2.0;
    let _ = super::run_molten_json(
        &[
            "mantle-coord",
            "lease-pin",
            "--state-root",
            state_str,
            "--lease-id",
            "lease-tamper-1",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa-pinned",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "9000",
            "--json",
        ],
        "lease-pin tamper",
    )?;
    let lease_path = state_root.join("mantle-coord").join("leases").join("lease-tamper-1.preserves");
    let orig_lease = std::fs::read(&lease_path)?;
    let mut mutated_lease = orig_lease.clone();
    let mid = mutated_lease.len() / 2;
    mutated_lease[mid] ^= 0x55;
    std::fs::write(&lease_path, &mutated_lease)?;
    super::assert_molten_denied(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_str,
            "--host",
            "aspen1",
            "--plan-digest",
            plan_2,
            "--evict",
            "/nix/store/zzz-reclaimable",
            "--now-ms",
            "3000",
            "--json",
        ],
        "mutated lease v2 envelope must fail closed",
    )?;
    std::fs::write(&lease_path, &orig_lease)?;
    debug_assert_ne!(mutated_lease, orig_lease);
    debug_assert!(lease_path.is_file());
    Ok(())
}

fn verify_trailing_replay_rejection(state_root: &std::path::Path, state_str: &str) -> super::TestResult {
    let bundle = super::hex_digest("replay-tamper");
    let _ = super::run_molten_json(
        &[
            "mantle-coord",
            "replay-record",
            "--state-root",
            state_str,
            "--replay-id",
            "replay-tamper-1",
            "--schema",
            "aspen.mantle.flake-replay-index-entry.v1",
            "--host",
            "aspen1",
            "--repo",
            "brittonr/aspen",
            "--rev",
            "deadbeef",
            "--target",
            ".#ci",
            "--bundle-blake3",
            &bundle,
            "--ticket",
            "blobaaaa",
            "--now-ms",
            "3000",
            "--json",
        ],
        "replay-record tamper",
    )?;
    let replay_path = state_root.join("mantle-coord").join("replays").join("replay-tamper-1.preserves");
    let mut replay_trailing = std::fs::read(&replay_path)?;
    replay_trailing.push(0x00);
    std::fs::write(&replay_path, &replay_trailing)?;
    super::assert_molten_denied(
        &["mantle-coord", "replay-list", "--state-root", state_str, "--json"],
        "trailing bytes on replay v2 envelope must fail closed",
    )?;
    debug_assert!(replay_trailing.ends_with(&[0x00]));
    debug_assert!(replay_path.is_file());
    Ok(())
}

// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]
#[test]
fn cli_mantle_coord_fails_closed_on_stale_fence_mutated_payload_and_legacy_json() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let state_root = tmp.path().join("v2-coord-fail-closed");
    let state_str = super::utf8_str(&state_root)?;
    let plan_1 = super::hex_digest("plan-v2-1");
    let plan_2 = super::hex_digest("plan-v2-2");

    verify_stale_fence_rejection(state_str, PlanPair {
        first: &plan_1,
        second: &plan_2,
    })?;
    verify_mutated_lease_rejection(&state_root, state_str, PlanDigest(&plan_2))?;
    verify_trailing_replay_rejection(&state_root, state_str)
}
