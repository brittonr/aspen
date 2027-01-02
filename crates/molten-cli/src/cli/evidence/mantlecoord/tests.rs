//! End-to-end CLI tests for `molten mantle-coord`.

#[derive(clap::Parser)]
struct Harness {
    #[command(subcommand)]
    command: super::input::MantleCoordCommand,
}

fn plan_hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn run_harness(argv: &[&str]) -> molten::failures::Result<()> {
    let parsed = <Harness as clap::Parser>::try_parse_from(argv).expect("parse mantle-coord harness args");
    super::run_mantle_coord_command(parsed.command)
}

fn exercise_lease_and_gc_flow(state_root: &std::path::Path, state_root_str: &str) {
    let digest = plan_hex("gc-plan-unit");
    assert_eq!(digest.len(), 64);
    run_harness(&[
        "mantle-coord",
        "lease-pin",
        "--state-root",
        state_root_str,
        "--lease-id",
        "build-lease-1",
        "--host",
        "aspen1",
        "--path",
        "/nix/store/aaa-active-build",
        "--now-ms",
        "1000",
        "--ttl-ms",
        "5000",
        "--json",
    ])
    .expect("lease-pin succeeds");

    run_harness(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_root_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &digest,
        "--evict",
        "/nix/store/aaa-active-build",
        "--now-ms",
        "2000",
        "--claim",
        "--json",
    ])
    .expect_err("active lease must block GC");

    run_harness(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_root_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &digest,
        "--evict",
        "/nix/store/aaa-active-build",
        "--now-ms",
        "6000",
        "--claim",
        "--json",
    ])
    .expect("expired lease allows GC claim");
    let fence = super::reclaim::load_host_fence(
        &state_root.join(super::input::MANTLE_COORD_DIR).join(super::input::GC_FENCES_SUBDIR),
        "britton-desktop",
    )
    .expect("load fence");
    assert_eq!(fence, 1);
}

fn exercise_replay_flow(state_root_str: &str) {
    let bundle_hex = plan_hex("bundle-1");
    assert_eq!(bundle_hex.len(), 64);
    assert!(!state_root_str.is_empty());
    run_harness(&[
        "mantle-coord",
        "replay-record",
        "--state-root",
        state_root_str,
        "--replay-id",
        "replay-001",
        "--schema",
        "aspen.mantle.flake-replay-index-entry.v1",
        "--host",
        "britton-desktop",
        "--repo",
        "OnixResearch/mantle",
        "--rev",
        "076dea2d4",
        "--target",
        ".#checks.x86_64-linux.ci",
        "--bundle-blake3",
        &bundle_hex,
        "--ticket",
        "blobaaabbbccc",
        "--now-ms",
        "7000",
        "--json",
    ])
    .expect("replay-record succeeds");

    run_harness(&[
        "mantle-coord",
        "replay-list",
        "--state-root",
        state_root_str,
        "--repo",
        "OnixResearch/mantle",
        "--host",
        "britton-desktop",
        "--json",
    ])
    .expect("replay-list succeeds");
}

#[test]
fn clap_parses_all_mantle_coord_subcommands_and_roundtrips() {
    let workspace = crate::test_support::process_workspace("cli-mantle-coord").expect("isolated workspace");
    let state_root = workspace.join("state");
    let state_root_str = state_root.to_str().expect("utf8 state root");
    exercise_lease_and_gc_flow(&state_root, state_root_str);
    exercise_replay_flow(state_root_str);
}
