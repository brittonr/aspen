//! End-to-end CLI tests for `molten mantle-coord`.

use super::args::GC_FENCES_SUBDIR;
use super::args::MANTLE_COORD_DIR;
use super::gc::load_host_fence;

#[derive(clap::Parser)]
struct Harness {
    #[command(subcommand)]
    command: super::MantleCoordCommand,
}

fn plan_hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

#[test]
fn clap_parses_all_mantle_coord_subcommands_and_roundtrips() {
    let workspace = crate::test_support::process_workspace("cli-mantle-coord").expect("isolated workspace");
    let state_root = workspace.join("state");
    let state_root_str = state_root.to_str().expect("utf8 state root");
    let digest = plan_hex("gc-plan-unit");

    // 1. Pin an active fleet build lease.
    let pin = <Harness as clap::Parser>::try_parse_from([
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
    .expect("parse lease-pin");
    super::run_mantle_coord_command(pin.command).expect("lease-pin succeeds");

    // 2. Active lease blocks gc-plan-check.
    let blocked = <Harness as clap::Parser>::try_parse_from([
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
    .expect("parse gc-plan-check blocked");
    super::run_mantle_coord_command(blocked.command).expect_err("active lease must block GC");

    // 3. Expired lease allows gc-plan-check --claim and increments fence.
    let allowed = <Harness as clap::Parser>::try_parse_from([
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
    .expect("parse gc-plan-check allowed");
    super::run_mantle_coord_command(allowed.command).expect("expired lease allows GC claim");
    let fence = load_host_fence(&state_root.join(MANTLE_COORD_DIR).join(GC_FENCES_SUBDIR), "britton-desktop")
        .expect("load fence");
    assert_eq!(fence, 1);

    // 4. Record and list a flake-replay bundle.
    let bundle_hex = plan_hex("bundle-1");
    let rec = <Harness as clap::Parser>::try_parse_from([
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
    .expect("parse replay-record");
    super::run_mantle_coord_command(rec.command).expect("replay-record succeeds");

    let list = <Harness as clap::Parser>::try_parse_from([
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
    .expect("parse replay-list");
    super::run_mantle_coord_command(list.command).expect("replay-list succeeds");
}
