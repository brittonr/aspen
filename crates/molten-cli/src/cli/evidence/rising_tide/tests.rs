//! End-to-end CLI tests for `molten rising-tide`.

use super::args::DEFAULT_SIGNING_KEY_FILE;
use super::io::read_bounded_json;
use super::schedule::schedules_dir;

#[derive(clap::Parser)]
struct Harness {
    #[command(subcommand)]
    command: super::RisingTideCommand,
}

fn gen_hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

#[test]
fn clap_parses_all_rising_tide_subcommands_and_end_to_end_flows() {
    let workspace = crate::test_support::process_workspace("cli-rising-tide").expect("isolated workspace");
    let state_root = workspace.join("state");
    let state_root_str = state_root.to_str().expect("utf8 state root");
    let candidate_gen = gen_hex("world-gen-v1");

    // 1. Emit DeterministicChaosControlVm receipt.
    let parsed_emit_vm = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "emit",
        "--state-root",
        state_root_str,
        "--repo",
        "Aspen",
        "--git-rev",
        "ba34236e6",
        "--host",
        "britton-desktop",
        "--arch",
        "x86_64-linux",
        "--generation-blake3",
        &candidate_gen,
        "--provenance",
        "deterministic_chaos_control_vm",
        "--status",
        "verified",
        "--non-claim",
        "does not claim macOS Darwin guest execution",
        "--profile",
        "chaos-vm-tier1",
        "--ttl-secs",
        "3600",
        "--logical-tick",
        "10",
        "--recorded-at-unix",
        "1000",
        "--json",
    ])
    .expect("clap parses emit");
    super::run_rising_tide_command(parsed_emit_vm.command).expect("emit vm receipt");

    // Confirm default signing key was generated in <state-root>/source-trust-signing.key.
    let key_path = state_root.join(DEFAULT_SIGNING_KEY_FILE);
    let seed = std::fs::read(&key_path).expect("generated key exists");
    assert_eq!(seed.len(), 32);
    let seed_arr: [u8; 32] = seed.try_into().expect("32-byte seed");
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed_arr);
    let trusted_pubkey = molten::rising_tide::verifying_key_id(&signing_key.verifying_key());

    // 2. Emit FreshPhysicalHost receipt.
    let parsed_emit_phys = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "emit",
        "--state-root",
        state_root_str,
        "--repo",
        "Aspen",
        "--git-rev",
        "ba34236e6",
        "--host",
        "aspen1",
        "--arch",
        "x86_64-linux",
        "--generation-blake3",
        &candidate_gen,
        "--provenance",
        "fresh_physical_host",
        "--status",
        "verified",
        "--non-claim",
        "does not claim cross-host network partition recovery",
        "--ttl-secs",
        "3600",
        "--logical-tick",
        "11",
        "--recorded-at-unix",
        "1005",
        "--json",
    ])
    .expect("clap parses emit phys");
    super::run_rising_tide_command(parsed_emit_phys.command).expect("emit physical receipt");

    // 3. Schedule set & schedule-due (non-KVM skips KVM; KVM claims and bumps fence).
    let parsed_sched_set = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "schedule-set",
        "--state-root",
        state_root_str,
        "--schedule-id",
        "kvm-tier1",
        "--profile",
        "chaos-vm-tier1",
        "--interval-secs",
        "3600",
        "--require-verify-kvm",
        "--require-arch",
        "x86_64-linux",
        "--next-due-unix",
        "1000",
        "--json",
    ])
    .expect("clap parses schedule-set");
    super::run_rising_tide_command(parsed_sched_set.command).expect("schedule-set");

    let parsed_due_non_kvm = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "schedule-due",
        "--state-root",
        state_root_str,
        "--host",
        "britton-mac-pro",
        "--arch",
        "aarch64-darwin",
        "--now-unix",
        "1200",
        "--claim",
        "--json",
    ])
    .expect("clap parses schedule-due non-kvm");
    super::run_rising_tide_command(parsed_due_non_kvm.command).expect("non-kvm schedule-due");
    let after_non_kvm: molten::rising_tide::RisingTideSchedule =
        read_bounded_json(&schedules_dir(&state_root).join("kvm-tier1.json")).expect("read schedule");
    assert_eq!(after_non_kvm.generation_fence, 1, "non-KVM host must not claim KVM schedule");

    let parsed_due_kvm = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "schedule-due",
        "--state-root",
        state_root_str,
        "--host",
        "britton-desktop",
        "--arch",
        "x86_64-linux",
        "--verify-kvm",
        "--dev-kvm-present",
        "--now-unix",
        "1200",
        "--claim",
        "--json",
    ])
    .expect("clap parses schedule-due kvm");
    super::run_rising_tide_command(parsed_due_kvm.command).expect("kvm schedule-due claim");
    let after_kvm: molten::rising_tide::RisingTideSchedule =
        read_bounded_json(&schedules_dir(&state_root).join("kvm-tier1.json")).expect("read claimed schedule");
    assert_eq!(after_kvm.generation_fence, 2);
    assert_eq!(after_kvm.next_due_unix_secs, 4800);
    assert_eq!(after_kvm.last_claimed_by.as_deref(), Some("britton-desktop"));

    // 4. Matrix succeeds and verifies signatures against pinned trusted pubkey.
    let parsed_matrix = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "matrix",
        "--state-root",
        state_root_str,
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &trusted_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("clap parses matrix");
    super::run_rising_tide_command(parsed_matrix.command).expect("matrix succeeds");

    // 5. Promote-check allows when all required classes are verified & fresh.
    let parsed_promote_allow = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "promote-check",
        "--state-root",
        state_root_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &trusted_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("clap parses promote-check allow");
    super::run_rising_tide_command(parsed_promote_allow.command).expect("promote-check allows");

    // 6. Promote-check denies when CrossHostLive is also required but missing.
    let parsed_promote_deny = <Harness as clap::Parser>::try_parse_from([
        "rising-tide",
        "promote-check",
        "--state-root",
        state_root_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "cross_host_live",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &trusted_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("clap parses promote-check deny");
    super::run_rising_tide_command(parsed_promote_deny.command)
        .expect_err("promote-check denies missing CrossHostLive");
}
