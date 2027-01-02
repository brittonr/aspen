pub(super) fn verify_recording(state_str: &str) -> super::TestResult {
    let bundle_1 = super::hex_digest("flake-replay-bundle-1");
    let bundle_2 = super::hex_digest("debug-snapshot-bundle-2");
    let rec_1_args = [
        "mantle-coord",
        "replay-record",
        "--state-root",
        state_str,
        "--replay-id",
        "mantle-ci-fail-001",
        "--schema",
        "aspen.mantle.flake-replay-index-entry.v1",
        "--host",
        "aspen1",
        "--repo",
        "OnixResearch/mantle",
        "--rev",
        "dd2bebab8",
        "--target",
        ".#checks.x86_64-linux.store-gc",
        "--bundle-blake3",
        &bundle_1,
        "--ticket",
        "blobaaaa11112222",
        "--now-ms",
        "7000",
        "--json",
    ];
    let rec_1_json = super::run_molten_json(&rec_1_args, "replay-record 1")?;
    assert_eq!(rec_1_json["record"]["replay_id"], serde_json::json!("mantle-ci-fail-001"));
    debug_assert_ne!(bundle_1, bundle_2);
    let _ = super::run_molten_json(&rec_1_args, "idempotent replay-record")?;

    let mut conflict_args = rec_1_args;
    conflict_args[13] = "different-rev";
    super::assert_molten_denied(&conflict_args, "conflicting replay-id must fail closed")?;

    let _ = super::run_molten_json(
        &[
            "mantle-coord",
            "replay-record",
            "--state-root",
            state_str,
            "--replay-id",
            "aspen-debug-002",
            "--schema",
            "mantle.debug-snapshot.v1",
            "--host",
            "britton-desktop",
            "--repo",
            "brittonr/aspen",
            "--rev",
            "076dea2d4",
            "--target",
            ".#packages.x86_64-linux.molten",
            "--bundle-blake3",
            &bundle_2,
            "--ticket",
            "iroh://peer-desktop/blob/cafebabe",
            "--now-ms",
            "6800",
            "--json",
        ],
        "replay-record 2",
    )?;
    Ok(())
}

pub(super) fn verify_filters(state_str: &str) -> super::TestResult {
    let list_all_json = super::run_molten_json(
        &["mantle-coord", "replay-list", "--state-root", state_str, "--json"],
        "replay-list all",
    )?;
    assert_eq!(list_all_json["count"], serde_json::json!(2));
    assert_eq!(list_all_json["records"][0]["replay_id"], serde_json::json!("aspen-debug-002"));
    assert_eq!(list_all_json["records"][1]["replay_id"], serde_json::json!("mantle-ci-fail-001"));

    let list_repo_json = super::run_molten_json(
        &[
            "mantle-coord",
            "replay-list",
            "--state-root",
            state_str,
            "--repo",
            "OnixResearch/mantle",
            "--json",
        ],
        "replay-list repo",
    )?;
    assert_eq!(list_repo_json["count"], serde_json::json!(1));
    assert_eq!(list_repo_json["records"][0]["replay_id"], serde_json::json!("mantle-ci-fail-001"));

    let list_host_json = super::run_molten_json(
        &[
            "mantle-coord",
            "replay-list",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--json",
        ],
        "replay-list host",
    )?;
    assert_eq!(list_host_json["count"], serde_json::json!(1));
    assert_eq!(list_host_json["records"][0]["replay_id"], serde_json::json!("aspen-debug-002"));
    Ok(())
}
