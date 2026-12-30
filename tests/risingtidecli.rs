#![forbid(unsafe_code)]

fn molten_bin() -> &'static str {
    env!("CARGO_BIN_EXE_molten")
}

fn gen_hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn try_run_molten(args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new(molten_bin()).args(args).output()
}

#[test]
fn end_to_end_emit_matrix_schedule_and_promote_check_cli() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_root = tmp.path().join("aspen-state");
    let state_str = state_root.to_str().expect("utf8 state root");
    let candidate_gen = gen_hex("fleet-gen-2026-12-20");
    let stale_gen = gen_hex("fleet-gen-stale");

    // 1. Emit DeterministicChaosControlVm receipt for Aspen.
    let emit_vm = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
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
        "does not claim Apple Silicon Darwin boot",
        "--profile",
        "chaos-vm-tier1",
        "--ttl-secs",
        "3600",
        "--logical-tick",
        "100",
        "--recorded-at-unix",
        "2000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(emit_vm.status.success(), "emit vm failed: stderr={}", String::from_utf8_lossy(&emit_vm.stderr));
    let vm_json: serde_json::Value = serde_json::from_slice(&emit_vm.stdout).expect("parse emit vm json");
    let vm_blake3 = vm_json["receipt_blake3"].as_str().expect("receipt_blake3 string");
    let signer_pubkey = vm_json["receipt"]["signer_key_id"].as_str().expect("signer_key_id string").to_owned();
    assert_eq!(vm_blake3.len(), 64);
    assert_eq!(vm_json["envelope_encoding"], serde_json::json!("kamacite-preserves-packed-canonical-v2"));
    assert_eq!(vm_json["envelope_digest_blake3"].as_str().expect("envelope digest").len(), 64);
    let vm_receipt_file = state_root.join("rising-tide").join("receipts").join(format!("{vm_blake3}.preserves"));
    assert!(vm_receipt_file.exists(), "canonical Preserves v2 receipt envelope written atomically");
    let (_, decoded_env) = molten::rising_tide::decode_rising_tide_receipt_envelope(
        &std::fs::read(&vm_receipt_file).expect("read vm receipt envelope"),
    )
    .expect("receipt file must decode as canonical kamacite-preserves-packed-canonical-v2 vein_envelope");
    assert_eq!(
        decoded_env.envelope_digest().as_hex(),
        vm_json["envelope_digest_blake3"].as_str().expect("envelope digest")
    );

    // 2. Emit LoopbackUnit receipt — must NOT satisfy FreshPhysicalHost!
    let emit_unit = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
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
        "loopback_unit",
        "--status",
        "verified",
        "--non-claim",
        "unit test only; does not claim physical hardware boot",
        "--ttl-secs",
        "3600",
        "--recorded-at-unix",
        "2001",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(emit_unit.status.success());

    // 3. Emit NotApplicable FreshPhysicalHost receipt — must NOT pass promote-check!
    let emit_na = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
        "--repo",
        "Aspen",
        "--git-rev",
        "ba34236e6",
        "--host",
        "britton-mac-pro",
        "--arch",
        "aarch64-darwin",
        "--generation-blake3",
        &candidate_gen,
        "--provenance",
        "fresh_physical_host",
        "--status",
        "not_applicable",
        "--non-claim",
        "macOS host cannot run Linux physical boot qualification",
        "--ttl-secs",
        "3600",
        "--recorded-at-unix",
        "2002",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(emit_na.status.success());

    // 4. promote-check MUST DENY (exit non-zero) while printing valid JSON verdict.
    let deny_out = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &signer_pubkey,
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!deny_out.status.success(), "promote-check must exit non-zero on deny");
    let deny_verdict: serde_json::Value = serde_json::from_slice(&deny_out.stdout).expect("deny verdict is valid json");
    assert_eq!(deny_verdict["allowed"], serde_json::json!(false));
    assert_eq!(deny_verdict["decision"], serde_json::json!("deny"));

    // 5. Emit real FreshPhysicalHost Verified receipt -> promote-check MUST ALLOW (exit 0).
    let emit_phys = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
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
        "single-node physical host check; does not claim multi-host failover",
        "--ttl-secs",
        "3600",
        "--recorded-at-unix",
        "2010",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(emit_phys.status.success());

    let allow_out = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &signer_pubkey,
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(
        allow_out.status.success(),
        "promote-check allow failed: stderr={}",
        String::from_utf8_lossy(&allow_out.stderr)
    );
    let allow_verdict: serde_json::Value =
        serde_json::from_slice(&allow_out.stdout).expect("allow verdict is valid json");
    assert_eq!(allow_verdict["allowed"], serde_json::json!(true));
    assert_eq!(allow_verdict["decision"], serde_json::json!("allow"));

    // 6. Expired TTL -> promote-check MUST DENY (exit non-zero).
    let expired_out = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &signer_pubkey,
        "--now-unix",
        "9000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!expired_out.status.success(), "expired TTL must deny");

    // 6b. MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS env allowlist works when --trusted-pubkey is omitted,
    // while an empty env fails closed against self-signed receipts.
    let env_allow = std::process::Command::new(molten_bin())
        .env("MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS", &signer_pubkey)
        .args([
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            &candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--now-unix",
            "2100",
            "--json",
        ])
        .output()
        .expect("spawn env allow");
    assert!(env_allow.status.success(), "env trust roots should allow");
    let empty_env_deny = std::process::Command::new(molten_bin())
        .env("MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS", "")
        .args([
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            &candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--now-unix",
            "2100",
            "--json",
        ])
        .output()
        .expect("spawn empty env deny");
    assert!(!empty_env_deny.status.success(), "empty trust roots must fail closed");

    // 7. Matrix returns 9 repos × 6 columns, verifies trusted pubkey, and rejects untrusted pubkey.
    let matrix_out = try_run_molten(&[
        "rising-tide",
        "matrix",
        "--state-root",
        state_str,
        "--expected-rev",
        "Aspen=ba34236e6",
        "--expected-gen",
        &format!("britton-desktop={candidate_gen}"),
        "--trusted-pubkey",
        &signer_pubkey,
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(matrix_out.status.success());
    let matrix_json: serde_json::Value = serde_json::from_slice(&matrix_out.stdout).expect("parse matrix json");
    assert_eq!(matrix_json["rows"].as_array().expect("rows array").len(), 9);
    assert_eq!(matrix_json["columns"].as_array().expect("columns array").len(), 6);

    // Wrong trusted pubkey rejects receipts in matrix so Aspen VM is not_recorded.
    let wrong_key = ed25519_dalek::SigningKey::from_bytes(&[77u8; 32]);
    let wrong_pub_hex = molten::rising_tide::verifying_key_id(&wrong_key.verifying_key());
    let untrusted_matrix = try_run_molten(&[
        "rising-tide",
        "matrix",
        "--state-root",
        state_str,
        "--trusted-pubkey",
        &wrong_pub_hex,
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(untrusted_matrix.status.success());
    let untrusted_json: serde_json::Value =
        serde_json::from_slice(&untrusted_matrix.stdout).expect("parse untrusted matrix");
    assert!(!untrusted_json["rejected_receipts"].as_array().expect("rejected_receipts").is_empty());

    // 8. Schedule set + due + atomic claim fencing.
    let sched_set = try_run_molten(&[
        "rising-tide",
        "schedule-set",
        "--state-root",
        state_str,
        "--schedule-id",
        "chaos-vm-nightly",
        "--profile",
        "chaoscontrol-vm-tier1",
        "--interval-secs",
        "7200",
        "--require-verify-kvm",
        "--require-arch",
        "x86_64-linux",
        "--next-due-unix",
        "2000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(sched_set.status.success());

    // Non-KVM host skips KVM schedule even with --claim.
    let non_kvm_due = try_run_molten(&[
        "rising-tide",
        "schedule-due",
        "--state-root",
        state_str,
        "--host",
        "britton-mac-pro",
        "--arch",
        "aarch64-darwin",
        "--now-unix",
        "2100",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(non_kvm_due.status.success());
    let non_kvm_json: serde_json::Value = serde_json::from_slice(&non_kvm_due.stdout).expect("non-kvm json");
    assert_eq!(non_kvm_json["evaluation"]["due"].as_array().expect("due").len(), 0);
    assert_eq!(non_kvm_json["evaluation"]["skipped"][0]["reason"], serde_json::json!("verify_kvm_disabled"));

    // KVM host claims schedule, bumping fence to 2 and advancing next_due to 9300.
    let kvm_claim_1 = try_run_molten(&[
        "rising-tide",
        "schedule-due",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--arch",
        "x86_64-linux",
        "--verify-kvm",
        "--dev-kvm-present",
        "--now-unix",
        "2100",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(kvm_claim_1.status.success());
    let claim1_json: serde_json::Value = serde_json::from_slice(&kvm_claim_1.stdout).expect("claim1 json");
    assert_eq!(claim1_json["evaluation"]["due"].as_array().expect("due").len(), 1);
    assert_eq!(claim1_json["evaluation"]["due"][0]["generation_fence"], serde_json::json!(2));
    assert_eq!(claim1_json["evaluation"]["due"][0]["next_due_unix_secs"], serde_json::json!(9300));

    // Second KVM node at same timestamp CANNOT duplicate-claim the window.
    let kvm_claim_2 = try_run_molten(&[
        "rising-tide",
        "schedule-due",
        "--state-root",
        state_str,
        "--host",
        "aspen2",
        "--arch",
        "x86_64-linux",
        "--verify-kvm",
        "--dev-kvm-present",
        "--now-unix",
        "2100",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(kvm_claim_2.status.success());
    let claim2_json: serde_json::Value = serde_json::from_slice(&kvm_claim_2.stdout).expect("claim2 json");
    assert_eq!(claim2_json["evaluation"]["due"].as_array().expect("due").len(), 0);
    assert_eq!(claim2_json["evaluation"]["skipped"][0]["reason"], serde_json::json!("not_yet_due"));

    // 9. Tampering with a receipt envelope on disk causes TamperedContentHash rejection and deny!
    let (mut tampered_receipt, _) = molten::rising_tide::decode_rising_tide_receipt_envelope(
        &std::fs::read(&vm_receipt_file).expect("read vm receipt"),
    )
    .expect("decode vm receipt envelope");
    tampered_receipt.git_rev = String::from("tampered-sha");
    let resealed =
        molten::rising_tide::encode_rising_tide_receipt_envelope(&tampered_receipt).expect("reseal tampered envelope");
    std::fs::write(&vm_receipt_file, resealed.canonical_bytes()).expect("write tampered receipt envelope");

    let tampered_promote = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--trusted-pubkey",
        &signer_pubkey,
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!tampered_promote.status.success(), "tampered receipt must deny promotion");
    let tampered_verdict: serde_json::Value =
        serde_json::from_slice(&tampered_promote.stdout).expect("tampered verdict json");
    assert_eq!(tampered_verdict["allowed"], serde_json::json!(false));
    assert!(
        tampered_verdict["rejected_receipts"]
            .as_array()
            .expect("rejected_receipts")
            .iter()
            .any(|item| item["reason"] == serde_json::json!("tampered_content_hash"))
    );

    // 10. Signed hardware break-glass allows promotion for candidate_gen and denies stale_gen.
    let bg_key = ed25519_dalek::SigningKey::from_bytes(&[55u8; 32]);
    let bg_pubkey = molten::rising_tide::verifying_key_id(&bg_key.verifying_key());
    let mut bg = molten::rising_tide::HardwareBreakGlass {
        schema: String::from(molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: candidate_gen.clone(),
        approver_kind: String::from("iphone-secure-enclave-faceid"),
        reason: String::from("operator hardware approval for emergency rollout"),
        non_claims: vec![String::from(
            "ChaosControl VM receipt tampered; operator audited manually",
        )],
        issued_at_unix_secs: 2000,
        expires_at_unix_secs: 3000,
        signer_key_id: String::new(),
        signature_hex: String::new(),
    };
    bg.sign_with_key(&bg_key).expect("sign break-glass");
    let bg_path = tmp.path().join("break-glass.json");
    std::fs::write(&bg_path, serde_json::to_vec_pretty(&bg).expect("serialize bg")).expect("write bg");

    // Self-signed break-glass from an untrusted key MUST fail closed.
    let bg_untrusted = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--trusted-pubkey",
        &signer_pubkey,
        "--break-glass",
        bg_path.to_str().expect("utf8 bg path"),
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!bg_untrusted.status.success(), "untrusted break-glass signer must fail closed");

    let bg_allow = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--trusted-pubkey",
        &bg_pubkey,
        "--break-glass",
        bg_path.to_str().expect("utf8 bg path"),
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(
        bg_allow.status.success(),
        "valid break-glass should allow: stderr={}",
        String::from_utf8_lossy(&bg_allow.stderr)
    );
    let bg_verdict: serde_json::Value = serde_json::from_slice(&bg_allow.stdout).expect("bg verdict json");
    assert_eq!(bg_verdict["decision"], serde_json::json!("allow_with_break_glass"));
    assert_eq!(bg_verdict["break_glass_used"], serde_json::json!(true));

    // Replaying the same break-glass against stale_gen MUST DENY.
    let bg_replay_deny = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &stale_gen,
        "--require",
        "deterministic_chaos_control_vm",
        "--trusted-pubkey",
        &bg_pubkey,
        "--break-glass",
        bg_path.to_str().expect("utf8 bg path"),
        "--now-unix",
        "2100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!bg_replay_deny.status.success(), "break-glass replay on wrong gen must deny");
}

#[test]
fn cli_fail_closed_signing_key_schedule_traversal_and_dev_kvm_check() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_root = tmp.path().join("state");
    let state_str = state_root.to_str().expect("utf8 state root");
    let candidate_gen = gen_hex("gen-fail-closed");

    // 1. Corrupt/short signing key fails closed and writes no receipt.
    let bad_key_path = tmp.path().join("bad.key");
    std::fs::write(&bad_key_path, b"too-short").expect("write bad key");
    let bad_emit = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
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
        "single node",
        "--signing-key",
        bad_key_path.to_str().expect("utf8 bad key"),
    ])
    .expect("spawn molten binary");
    assert!(!bad_emit.status.success(), "corrupt signing key must fail closed");
    assert!(!state_root.join("rising-tide").join("receipts").exists());

    // 2. Explicit 64-hex signing key works and binds exact verifying key.
    let seed = [0x42u8; 32];
    let expected_key = ed25519_dalek::SigningKey::from_bytes(&seed);
    let expected_pubkey = molten::rising_tide::verifying_key_id(&expected_key.verifying_key());
    let hex_key_path = tmp.path().join("explicit.hex.key");
    std::fs::write(&hex_key_path, format!("{}\n", hex::encode(seed))).expect("write hex key");
    let good_emit = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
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
        "explicit key test",
        "--signing-key",
        hex_key_path.to_str().expect("utf8 hex key"),
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(good_emit.status.success());
    let emit_json: serde_json::Value = serde_json::from_slice(&good_emit.stdout).expect("parse emit json");
    assert_eq!(emit_json["receipt"]["signer_key_id"].as_str(), Some(expected_pubkey.as_str()));

    // 3. Path traversal in schedule-id fails closed.
    let traversal = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(!traversal.status.success(), "schedule-id traversal must fail closed");

    // 4. schedule-due with --verify-kvm but WITHOUT --dev-kvm-present skips honestly.
    let sched_set = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(sched_set.status.success());

    let missing_dev_kvm = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(missing_dev_kvm.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&missing_dev_kvm.stdout).expect("parse due json");
    assert_eq!(parsed["evaluation"]["due"].as_array().expect("due").len(), 0);
    assert_eq!(parsed["evaluation"]["skipped"][0]["reason"], serde_json::json!("dev_kvm_absent"));
}

#[test]
fn cli_rejects_symlinks_traversal_schedule_stem_mismatch_superseding_failure_and_future_break_glass() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let candidate_gen = gen_hex("gen-hardening-regression");

    // 1. Newer Failed receipt supersedes older Verified receipt on same host -> promote-check DENIES.
    let supersede_root = tmp.path().join("supersede-state");
    let supersede_str = supersede_root.to_str().expect("utf8 supersede root");
    let emit_old_ok = try_run_molten(&[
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
        &candidate_gen,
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
    ])
    .expect("spawn molten binary");
    assert!(emit_old_ok.status.success());
    let old_ok_json: serde_json::Value = serde_json::from_slice(&emit_old_ok.stdout).expect("parse old ok json");
    let supersede_pubkey =
        old_ok_json["receipt"]["signer_key_id"].as_str().expect("supersede signer_key_id").to_owned();

    let allow_before_fail = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        supersede_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &supersede_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(allow_before_fail.status.success());

    let emit_newer_fail = try_run_molten(&[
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
        &candidate_gen,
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
    ])
    .expect("spawn molten binary");
    assert!(emit_newer_fail.status.success());

    let deny_after_fail = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        supersede_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "fresh_physical_host",
        "--expected-rev",
        "Aspen=ba34236e6",
        "--trusted-pubkey",
        &supersede_pubkey,
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!deny_after_fail.status.success(), "newer Failed receipt must supersede older Verified receipt");
    let deny_json: serde_json::Value = serde_json::from_slice(&deny_after_fail.stdout).expect("parse deny json");
    assert_eq!(deny_json["allowed"], serde_json::json!(false));
    assert_eq!(deny_json["decision"], serde_json::json!("deny"));

    // 2. Future-dated HardwareBreakGlass fails closed via CLI.
    let bg_key = ed25519_dalek::SigningKey::from_bytes(&[88u8; 32]);
    let bg_pubkey = molten::rising_tide::verifying_key_id(&bg_key.verifying_key());
    let mut future_bg = molten::rising_tide::HardwareBreakGlass {
        schema: String::from(molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: candidate_gen.clone(),
        approver_kind: String::from("iphone-secure-enclave-faceid"),
        reason: String::from("future-dated approval"),
        non_claims: vec![String::from("not yet active")],
        issued_at_unix_secs: 5000,
        expires_at_unix_secs: 6000,
        signer_key_id: String::new(),
        signature_hex: String::new(),
    };
    future_bg.sign_with_key(&bg_key).expect("sign future bg");
    let future_bg_path = tmp.path().join("future-bg.json");
    std::fs::write(&future_bg_path, serde_json::to_vec_pretty(&future_bg).expect("serialize future bg"))
        .expect("write future bg");

    let future_bg_deny = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        supersede_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "fresh_physical_host",
        "--trusted-pubkey",
        &bg_pubkey,
        "--break-glass",
        future_bg_path.to_str().expect("utf8 future bg"),
        "--now-unix",
        "1200",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!future_bg_deny.status.success(), "future-dated break-glass must fail closed");

    // 3. Mismatched schedule filename stem (`a.json` containing `schedule_id: "b"`) fails closed.
    let sched_mismatch_root = tmp.path().join("sched-mismatch");
    let sched_dir = sched_mismatch_root.join("rising-tide").join("schedules");
    std::fs::create_dir_all(&sched_dir).expect("create sched dir");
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
    std::fs::write(
        sched_dir.join("a.json"),
        serde_json::to_vec_pretty(&mismatched_schedule).expect("serialize schedule"),
    )
    .expect("write mismatched schedule");
    let mismatch_out = try_run_molten(&[
        "rising-tide",
        "schedule-due",
        "--state-root",
        sched_mismatch_root.to_str().expect("utf8 mismatch root"),
        "--host",
        "aspen1",
        "--arch",
        "x86_64-linux",
        "--now-unix",
        "200",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!mismatch_out.status.success(), "mismatched schedule filename stem must fail closed");

    // 4. Symlink in `receipts/` fails closed.
    let sym_receipts_root = tmp.path().join("sym-receipts");
    let sym_receipts_dir = sym_receipts_root.join("rising-tide").join("receipts");
    std::fs::create_dir_all(&sym_receipts_dir).expect("create sym receipts dir");
    let decoy = tmp.path().join("decoy.json");
    std::fs::write(&decoy, b"{}").expect("write decoy");
    rustix::fs::symlink(&decoy, sym_receipts_dir.join("link.json")).expect("create receipt symlink");
    let sym_matrix = try_run_molten(&[
        "rising-tide",
        "matrix",
        "--state-root",
        sym_receipts_root.to_str().expect("utf8 sym receipts root"),
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!sym_matrix.status.success(), "symlink inside receipts/ must fail closed");

    // 5. Symlink in `schedules/` fails closed.
    let sym_sched_root = tmp.path().join("sym-schedules");
    let sym_sched_dir = sym_sched_root.join("rising-tide").join("schedules");
    std::fs::create_dir_all(&sym_sched_dir).expect("create sym sched dir");
    rustix::fs::symlink(&decoy, sym_sched_dir.join("link.json")).expect("create schedule symlink");
    let sym_due = try_run_molten(&[
        "rising-tide",
        "schedule-due",
        "--state-root",
        sym_sched_root.to_str().expect("utf8 sym sched root"),
        "--host",
        "aspen1",
        "--arch",
        "x86_64-linux",
        "--now-unix",
        "200",
    ])
    .expect("spawn molten binary");
    assert!(!sym_due.status.success(), "symlink inside schedules/ must fail closed");

    // 6. Symlink at `source-trust-signing.key` fails closed.
    let sym_key_root = tmp.path().join("sym-key");
    std::fs::create_dir_all(&sym_key_root).expect("create sym key root");
    let real_key = tmp.path().join("real.key");
    std::fs::write(&real_key, [0x33u8; 32]).expect("write real key");
    rustix::fs::symlink(&real_key, sym_key_root.join("source-trust-signing.key")).expect("create key symlink");
    let sym_key_emit = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        sym_key_root.to_str().expect("utf8 sym key root"),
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
        "symlink key test",
    ])
    .expect("spawn molten binary");
    assert!(!sym_key_emit.status.success(), "symlink source-trust-signing.key must fail closed");

    // 7. Symlink at `.claim.lock` fails closed.
    let sym_lock_root = tmp.path().join("sym-lock");
    let sym_lock_sched_dir = sym_lock_root.join("rising-tide").join("schedules");
    std::fs::create_dir_all(&sym_lock_sched_dir).expect("create sym lock dir");
    let lock_target = tmp.path().join("lock-target");
    std::fs::write(&lock_target, b"").expect("write lock target");
    rustix::fs::symlink(&lock_target, sym_lock_sched_dir.join(".claim.lock")).expect("create lock symlink");
    let sym_lock_set = try_run_molten(&[
        "rising-tide",
        "schedule-set",
        "--state-root",
        sym_lock_root.to_str().expect("utf8 sym lock root"),
        "--schedule-id",
        "safe-sched",
        "--profile",
        "p",
        "--interval-secs",
        "600",
    ])
    .expect("spawn molten binary");
    assert!(!sym_lock_set.status.success(), "symlink .claim.lock must fail closed");

    // 8. `..` traversal in `--state-root` fails closed, including with a nonexistent prefix before
    //    `..`.
    let traversal_root = format!("{}/../escape-state", tmp.path().to_str().expect("utf8 tmp"));
    let traversal_matrix = try_run_molten(&["rising-tide", "matrix", "--state-root", &traversal_root, "--json"])
        .expect("spawn molten binary");
    assert!(!traversal_matrix.status.success(), "`..` traversal in state-root must fail closed");

    let missing_prefix_traversal = format!("{}/missing/../escape-state", tmp.path().to_str().expect("utf8 tmp"));
    let missing_prefix_emit = try_run_molten(&[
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
        &candidate_gen,
        "--provenance",
        "fresh_physical_host",
        "--status",
        "verified",
        "--non-claim",
        "nonexistent prefix traversal test",
    ])
    .expect("spawn molten binary");
    assert!(
        !missing_prefix_emit.status.success(),
        "nonexistent prefix before `..` in state-root must fail closed"
    );
    assert!(!tmp.path().join("missing").exists(), "rejected traversal path must not create missing dir");
    assert!(
        !tmp.path().join("escape-state").exists(),
        "rejected traversal path must not create escape-state dir"
    );
}

// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]
#[test]
fn cli_rising_tide_fails_closed_on_trailing_bytes_corrupt_v2_envelope_and_legacy_json() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_root = tmp.path().join("v2-fail-closed");
    let state_str = state_root.to_str().expect("utf8 state root");
    let candidate_gen = gen_hex("gen-v2-fail-closed");

    let emit = try_run_molten(&[
        "rising-tide",
        "emit",
        "--state-root",
        state_str,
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
        "fresh_physical_host",
        "--status",
        "verified",
        "--non-claim",
        "v2 envelope fail-closed check",
        "--ttl-secs",
        "3600",
        "--recorded-at-unix",
        "1000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(emit.status.success(), "emit failed: {}", String::from_utf8_lossy(&emit.stderr));
    let emit_json: serde_json::Value = serde_json::from_slice(&emit.stdout).expect("emit json");
    let receipt_blake3 = emit_json["receipt_blake3"].as_str().expect("receipt_blake3");
    let signer_pubkey = emit_json["receipt"]["signer_key_id"].as_str().expect("signer_key_id");
    let receipt_path = state_root.join("rising-tide").join("receipts").join(format!("{receipt_blake3}.preserves"));
    let original_bytes = std::fs::read(&receipt_path).expect("read original envelope");

    // 1. Trailing garbage byte appended to canonical v2 envelope fails closed.
    let mut with_trailing = original_bytes.clone();
    with_trailing.push(0x00);
    std::fs::write(&receipt_path, &with_trailing).expect("write trailing bytes");
    let trailing_check = try_run_molten(&[
        "rising-tide",
        "promote-check",
        "--state-root",
        state_str,
        "--candidate-gen",
        &candidate_gen,
        "--require",
        "fresh_physical_host",
        "--trusted-pubkey",
        signer_pubkey,
        "--now-unix",
        "1100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!trailing_check.status.success(), "trailing bytes in v2 envelope must fail closed");

    // 2. Bit-flipped wire byte fails closed.
    let mut bit_flipped = original_bytes.clone();
    let idx = bit_flipped.len() / 2;
    bit_flipped[idx] ^= 0xff;
    std::fs::write(&receipt_path, &bit_flipped).expect("write bit-flipped envelope");
    let flipped_check = try_run_molten(&[
        "rising-tide",
        "matrix",
        "--state-root",
        state_str,
        "--trusted-pubkey",
        signer_pubkey,
        "--now-unix",
        "1100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!flipped_check.status.success(), "corrupted v2 envelope must fail closed");

    // 3. Raw legacy JSON written under `.preserves` fails closed.
    std::fs::write(&receipt_path, br#"{"schema":"aspen.rising-tide.receipt.v1"}"#).expect("write json as preserves");
    let json_as_preserves = try_run_molten(&[
        "rising-tide",
        "matrix",
        "--state-root",
        state_str,
        "--trusted-pubkey",
        signer_pubkey,
        "--now-unix",
        "1100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!json_as_preserves.status.success(), "raw JSON inside .preserves must fail closed");

    // 4. Restore valid `.preserves` and drop a legacy `.json` file into `receipts/` -> fails closed.
    std::fs::write(&receipt_path, &original_bytes).expect("restore valid envelope");
    std::fs::write(
        state_root.join("rising-tide").join("receipts").join("legacy.json"),
        br#"{"schema":"aspen.rising-tide.receipt.v1"}"#,
    )
    .expect("write legacy json");
    let legacy_json_check = try_run_molten(&[
        "rising-tide",
        "matrix",
        "--state-root",
        state_str,
        "--trusted-pubkey",
        signer_pubkey,
        "--now-unix",
        "1100",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!legacy_json_check.status.success(), "legacy .json receipt in receipts/ must fail closed");
}
