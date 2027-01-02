//! End-to-end CLI tests for `molten rising-tide`.

#[derive(clap::Parser)]
struct Harness {
    #[command(subcommand)]
    command: super::input::RisingTideCommand,
}

fn gen_hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn run_harness(argv: &[&str]) -> molten::failures::Result<()> {
    let parsed = <Harness as clap::Parser>::try_parse_from(argv).expect("clap parses rising-tide args");
    super::run_rising_tide_command(parsed.command)
}

fn emit_vm_receipt_and_read_pubkey(state_root: &std::path::Path, candidate_gen: &str) -> String {
    assert_eq!(candidate_gen.len(), 64);
    let state_root_str = state_root.to_str().expect("utf8 state root");
    run_harness(&[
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
        candidate_gen,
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
    .expect("emit vm receipt");

    let key_path = state_root.join(super::input::DEFAULT_SIGNING_KEY_FILE);
    let seed = std::fs::read(&key_path).expect("generated key exists");
    assert_eq!(seed.len(), 32);
    let seed_arr: [u8; 32] = seed.try_into().expect("32-byte seed");
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed_arr);
    molten::rising_tide::verifying_key_id(&signing_key.verifying_key())
}

fn emit_physical_receipt(state_root: &std::path::Path, candidate_gen: &str) {
    let state_root_str = state_root.to_str().expect("utf8 state root");
    assert!(!state_root_str.is_empty());
    assert_eq!(candidate_gen.len(), 64);
    run_harness(&[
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
        candidate_gen,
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
    .expect("emit physical receipt");
}

fn emit_vm_and_physical_receipts(state_root: &std::path::Path, candidate_gen: &str) -> String {
    let trusted_pubkey = emit_vm_receipt_and_read_pubkey(state_root, candidate_gen);
    emit_physical_receipt(state_root, candidate_gen);
    trusted_pubkey
}

fn exercise_schedule_claim_flow(state_root: &std::path::Path, state_root_str: &str) {
    run_harness(&[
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
    .expect("schedule-set");

    run_harness(&[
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
    .expect("non-kvm schedule-due");
    let sched_file = super::cadence::schedules_dir(state_root).join("kvm-tier1.json");
    let after_non_kvm: molten::rising_tide::RisingTideSchedule =
        super::io::read_bounded_json(&sched_file).expect("read schedule");
    assert_eq!(after_non_kvm.generation_fence, 1, "non-KVM host must not claim KVM schedule");

    run_harness(&[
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
    .expect("kvm schedule-due claim");
    let after_kvm: molten::rising_tide::RisingTideSchedule =
        super::io::read_bounded_json(&sched_file).expect("read claimed schedule");
    assert_eq!(after_kvm.generation_fence, 2);
    assert_eq!(after_kvm.next_due_unix_secs, 4800);
    assert_eq!(after_kvm.last_claimed_by.as_deref(), Some("britton-desktop"));
}

struct MatrixPromoteInput<'a> {
    state_root_str: &'a str,
    candidate_gen: &'a str,
    trusted_pubkey: &'a str,
}

fn exercise_matrix_and_promote_flow(input: MatrixPromoteInput<'_>) {
    let MatrixPromoteInput {
        state_root_str,
        candidate_gen,
        trusted_pubkey,
    } = input;
    assert_eq!(candidate_gen.len(), 64);
    assert!(!trusted_pubkey.is_empty());
    run_harness(&[
        "rising-tide",
        "matrix",
        "--state-root",
        state_root_str,
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        trusted_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("matrix succeeds");

    run_harness(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_root_str,
        "--candidate-gen",
        candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        trusted_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("promote-check allows");

    run_harness(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_root_str,
        "--candidate-gen",
        candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "cross_host_live",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        trusted_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect_err("promote-check denies missing CrossHostLive");
}

#[test]
fn clap_parses_all_rising_tide_subcommands_and_end_to_end_flows() {
    let workspace = crate::test_support::process_workspace("cli-rising-tide").expect("isolated workspace");
    let state_root = workspace.join("state");
    let state_root_str = state_root.to_str().expect("utf8 state root");
    let candidate_gen = gen_hex("world-gen-v1");

    let trusted_pubkey = emit_vm_and_physical_receipts(&state_root, &candidate_gen);
    exercise_schedule_claim_flow(&state_root, state_root_str);
    exercise_matrix_and_promote_flow(MatrixPromoteInput {
        state_root_str,
        candidate_gen: &candidate_gen,
        trusted_pubkey: &trusted_pubkey,
    });
}
