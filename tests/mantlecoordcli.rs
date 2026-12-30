#![forbid(unsafe_code)]

fn molten_bin() -> &'static str {
    env!("CARGO_BIN_EXE_molten")
}

fn hex_digest(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn try_run_molten(args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new(molten_bin()).args(args).output()
}

#[test]
fn end_to_end_lease_pin_gc_plan_check_claim_and_replay_roundtrip() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_root = tmp.path().join("aspen-state");
    let state_str = state_root.to_str().expect("utf8 state root");
    let plan_digest_1 = hex_digest("mantle-gc-plan-1");
    let plan_digest_2 = hex_digest("mantle-gc-plan-2");

    // 1. Pin an active fleet build lease covering two store paths for [1000, 6000).
    let pin = try_run_molten(&[
        "mantle-coord",
        "lease-pin",
        "--state-root",
        state_str,
        "--lease-id",
        "fleet-build-42",
        "--host",
        "aspen1",
        "--path",
        "/nix/store/aaa-active-build",
        "--path",
        "/nix/store/bbb-toolchain",
        "--now-ms",
        "1000",
        "--ttl-ms",
        "5000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(pin.status.success(), "lease-pin failed: stderr={}", String::from_utf8_lossy(&pin.stderr));
    let pin_json: serde_json::Value = serde_json::from_slice(&pin.stdout).expect("parse lease-pin json");
    assert_eq!(pin_json["envelope_encoding"], serde_json::json!("kamacite-preserves-packed-canonical-v2"));
    assert_eq!(pin_json["lease"]["lease_id"], serde_json::json!("fleet-build-42"));
    assert_eq!(pin_json["lease"]["expires_at_ms"], serde_json::json!(6000));
    let lease_file = state_root.join("mantle-coord").join("leases").join("fleet-build-42.preserves");
    assert!(lease_file.is_file(), "lease persisted as canonical Preserves v2 vein_envelope");
    let (_, decoded_lease_env) =
        molten::mantle_coord::decode_gc_lease_envelope(&std::fs::read(&lease_file).expect("read lease env"))
            .expect("decode lease v2 envelope");
    assert_eq!(
        decoded_lease_env.envelope_digest().as_hex(),
        pin_json["envelope_digest_blake3"].as_str().expect("lease envelope digest")
    );

    // 2. Active lease MUST block gc-plan-check (exits non-zero, prints valid JSON Deny, no fence bump).
    let blocked = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &plan_digest_1,
        "--evict",
        "/nix/store/aaa-active-build",
        "--evict",
        "/nix/store/zzz-stale",
        "--now-ms",
        "4000",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!blocked.status.success(), "active lease must block GC with non-zero exit");
    let blocked_json: serde_json::Value = serde_json::from_slice(&blocked.stdout).expect("parse blocked json");
    assert_eq!(blocked_json["claimed"], serde_json::json!(false));
    assert_eq!(blocked_json["result"]["decision"], serde_json::json!("deny"));
    assert_eq!(blocked_json["result"]["conflicting_paths"], serde_json::json!(["/nix/store/aaa-active-build"]));
    assert_eq!(blocked_json["result"]["blocking_lease_ids"], serde_json::json!(["fleet-build-42"]));
    assert!(
        !state_root.join("mantle-coord").join("gc-fences").join("britton-desktop.preserves").exists(),
        "denied gc-plan-check must not write host fence"
    );

    // 3. Unpromoted Rising-Tide candidate root blocks GC.
    let cand_blocked = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &plan_digest_1,
        "--evict",
        "/nix/store/ccc-candidate-root",
        "--candidate-root",
        "/nix/store/ccc-candidate-root",
        "--now-ms",
        "4000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!cand_blocked.status.success(), "unpromoted candidate root must block GC");
    let cand_json: serde_json::Value = serde_json::from_slice(&cand_blocked.stdout).expect("parse cand json");
    assert_eq!(cand_json["result"]["decision"], serde_json::json!("deny"));
    assert_eq!(cand_json["result"]["conflicting_paths"], serde_json::json!(["/nix/store/ccc-candidate-root"]));

    // 4. Protected rescue/TCB path (explicit and built-in default `/etc/onixos/fleet-tcb-ca-path`)
    //    blocks GC.
    let tcb_blocked = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &plan_digest_1,
        "--evict",
        "/nix/store/ddd-onixos-rescue",
        "--evict",
        "/etc/onixos/fleet-tcb-ca-path",
        "--protected",
        "/nix/store/ddd-onixos-rescue",
        "--now-ms",
        "4000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!tcb_blocked.status.success(), "protected TCB/rescue paths must block GC");
    let tcb_json: serde_json::Value = serde_json::from_slice(&tcb_blocked.stdout).expect("parse tcb json");
    assert_eq!(tcb_json["result"]["decision"], serde_json::json!("deny"));
    assert_eq!(tcb_json["result"]["conflicting_paths"].as_array().expect("conflicts").len(), 2);

    // 5. After lease expiry (now_ms = 6000 >= expires_at_ms = 6000), GC is allowed and `--claim`
    //    atomically bumps host fence from 0 -> 1 and writes a durable GC decision receipt!
    let allow_1 = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &plan_digest_1,
        "--evict",
        "/nix/store/aaa-active-build",
        "--now-ms",
        "6000",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(
        allow_1.status.success(),
        "expired lease must allow GC: stderr={}",
        String::from_utf8_lossy(&allow_1.stderr)
    );
    let allow_1_json: serde_json::Value = serde_json::from_slice(&allow_1.stdout).expect("parse allow 1 json");
    assert_eq!(allow_1_json["claimed"], serde_json::json!(true));
    assert_eq!(allow_1_json["result"]["decision"], serde_json::json!("allow"));
    assert_eq!(allow_1_json["result"]["generation_fence"], serde_json::json!(1));
    let receipt_1_path = allow_1_json["receipt_path"].as_str().expect("receipt_path string");
    let fence_path = allow_1_json["fence_path"].as_str().expect("fence_path string");
    assert!(receipt_1_path.ends_with(".preserves"), "GC receipt persisted as .preserves v2 envelope");
    assert!(fence_path.ends_with(".preserves"), "host fence persisted as .preserves v2 envelope");
    assert!(std::path::Path::new(receipt_1_path).is_file(), "GC decision receipt written");
    assert!(std::path::Path::new(fence_path).is_file(), "host fence file written");
    let decoded_receipt =
        molten::mantle_coord::decode_gc_receipt_envelope(&std::fs::read(receipt_1_path).expect("read gc receipt"))
            .expect("decode canonical v2 GC receipt envelope");
    assert_eq!(
        decoded_receipt.decision_envelope.envelope_digest().as_hex(),
        allow_1_json["envelope_digest_blake3"].as_str().expect("decision envelope digest")
    );

    // 6. Second claimed GC increments host fence from 1 -> 2.
    let allow_2 = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &plan_digest_2,
        "--evict",
        "/nix/store/zzz-stale",
        "--now-ms",
        "6500",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(allow_2.status.success());
    let allow_2_json: serde_json::Value = serde_json::from_slice(&allow_2.stdout).expect("parse allow 2 json");
    assert_eq!(allow_2_json["result"]["generation_fence"], serde_json::json!(2));

    // 7. Record flake-replay + debug-snapshot bundles and roundtrip via replay-list filters.
    let bundle_1 = hex_digest("flake-replay-bundle-1");
    let bundle_2 = hex_digest("debug-snapshot-bundle-2");

    let rec_1 = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(rec_1.status.success(), "replay-record 1 failed: stderr={}", String::from_utf8_lossy(&rec_1.stderr));
    let rec_1_json: serde_json::Value = serde_json::from_slice(&rec_1.stdout).expect("parse rec 1 json");
    assert_eq!(rec_1_json["record"]["replay_id"], serde_json::json!("mantle-ci-fail-001"));

    // Idempotent replay-record with identical fields succeeds.
    let rec_1_dup = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(rec_1_dup.status.success(), "idempotent replay-record should succeed");

    // Conflicting replay-record with same replay-id fails closed.
    let rec_1_conflict = try_run_molten(&[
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
        "different-rev",
        "--target",
        ".#checks.x86_64-linux.store-gc",
        "--bundle-blake3",
        &bundle_1,
        "--ticket",
        "blobaaaa11112222",
        "--now-ms",
        "7000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!rec_1_conflict.status.success(), "conflicting replay-id must fail closed");

    let rec_2 = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(rec_2.status.success(), "replay-record 2 failed: stderr={}", String::from_utf8_lossy(&rec_2.stderr));

    // List all replays -> sorted chronologically (6800 before 7000).
    let list_all = try_run_molten(&["mantle-coord", "replay-list", "--state-root", state_str, "--json"])
        .expect("spawn molten binary");
    assert!(list_all.status.success());
    let list_all_json: serde_json::Value = serde_json::from_slice(&list_all.stdout).expect("parse list all");
    assert_eq!(list_all_json["count"], serde_json::json!(2));
    assert_eq!(list_all_json["records"][0]["replay_id"], serde_json::json!("aspen-debug-002"));
    assert_eq!(list_all_json["records"][1]["replay_id"], serde_json::json!("mantle-ci-fail-001"));

    // Filter by repo.
    let list_repo = try_run_molten(&[
        "mantle-coord",
        "replay-list",
        "--state-root",
        state_str,
        "--repo",
        "OnixResearch/mantle",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(list_repo.status.success());
    let list_repo_json: serde_json::Value = serde_json::from_slice(&list_repo.stdout).expect("parse list repo");
    assert_eq!(list_repo_json["count"], serde_json::json!(1));
    assert_eq!(list_repo_json["records"][0]["replay_id"], serde_json::json!("mantle-ci-fail-001"));

    // Filter by host.
    let list_host = try_run_molten(&[
        "mantle-coord",
        "replay-list",
        "--state-root",
        state_str,
        "--host",
        "britton-desktop",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(list_host.status.success());
    let list_host_json: serde_json::Value = serde_json::from_slice(&list_host.stdout).expect("parse list host");
    assert_eq!(list_host_json["count"], serde_json::json!(1));
    assert_eq!(list_host_json["records"][0]["replay_id"], serde_json::json!("aspen-debug-002"));
}

#[test]
fn cli_rejects_symlinks_traversal_stem_mismatch_and_invalid_inputs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let valid_digest = hex_digest("valid-digest");

    // 1. Symlink inside `mantle-coord/leases/` fails closed on `gc-plan-check`.
    let sym_leases_root = tmp.path().join("sym-leases");
    let sym_leases_dir = sym_leases_root.join("mantle-coord").join("leases");
    std::fs::create_dir_all(&sym_leases_dir).expect("create sym leases dir");
    let decoy = tmp.path().join("decoy.json");
    std::fs::write(&decoy, b"{}").expect("write decoy");
    rustix::fs::symlink(&decoy, sym_leases_dir.join("evil.json")).expect("create lease symlink");

    let sym_lease_check = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        sym_leases_root.to_str().expect("utf8 sym leases root"),
        "--host",
        "aspen1",
        "--plan-digest",
        &valid_digest,
        "--evict",
        "/nix/store/ok",
        "--now-ms",
        "1000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!sym_lease_check.status.success(), "symlink inside leases/ must fail closed");

    // 2. Symlink inside `mantle-coord/replays/` fails closed on `replay-list`.
    let sym_replays_root = tmp.path().join("sym-replays");
    let sym_replays_dir = sym_replays_root.join("mantle-coord").join("replays");
    std::fs::create_dir_all(&sym_replays_dir).expect("create sym replays dir");
    rustix::fs::symlink(&decoy, sym_replays_dir.join("evil.json")).expect("create replay symlink");
    let sym_replay_list = try_run_molten(&[
        "mantle-coord",
        "replay-list",
        "--state-root",
        sym_replays_root.to_str().expect("utf8 sym replays root"),
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!sym_replay_list.status.success(), "symlink inside replays/ must fail closed");

    // 3. Symlink at `mantle-coord/.coord.lock` fails closed on `lease-pin`.
    let sym_lock_root = tmp.path().join("sym-lock");
    let sym_lock_dir = sym_lock_root.join("mantle-coord");
    std::fs::create_dir_all(&sym_lock_dir).expect("create sym lock dir");
    let lock_target = tmp.path().join("lock-target");
    std::fs::write(&lock_target, b"").expect("write lock target");
    rustix::fs::symlink(&lock_target, sym_lock_dir.join(".coord.lock")).expect("create lock symlink");
    let sym_lock_pin = try_run_molten(&[
        "mantle-coord",
        "lease-pin",
        "--state-root",
        sym_lock_root.to_str().expect("utf8 sym lock root"),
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
    ])
    .expect("spawn molten binary");
    assert!(!sym_lock_pin.status.success(), "symlink .coord.lock must fail closed");

    // 4. Symlinked `--state-root` fails closed.
    let real_state = tmp.path().join("real-state");
    std::fs::create_dir_all(&real_state).expect("create real state");
    let symlink_state = tmp.path().join("symlink-state");
    rustix::fs::symlink(&real_state, &symlink_state).expect("create state-root symlink");
    let sym_state_pin = try_run_molten(&[
        "mantle-coord",
        "lease-pin",
        "--state-root",
        symlink_state.to_str().expect("utf8 symlink state"),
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
    ])
    .expect("spawn molten binary");
    assert!(!sym_state_pin.status.success(), "symlink state-root must fail closed");

    // 5. `..` traversal in `--state-root` (including nonexistent prefix before `..`) fails closed and
    //    creates zero directories!
    let missing_prefix_traversal = format!("{}/missing/../escape-state", tmp.path().to_str().expect("utf8 tmp"));
    let traversal_pin = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(!traversal_pin.status.success(), "missing/../ traversal in state-root must fail closed");
    assert!(!tmp.path().join("missing").exists(), "rejected traversal path must not create missing dir");
    assert!(
        !tmp.path().join("escape-state").exists(),
        "rejected traversal path must not create escape-state dir"
    );

    // 6. Traversal in `--lease-id`, `--replay-id`, or `--evict` fails closed.
    let clean_root = tmp.path().join("clean-state");
    let clean_str = clean_root.to_str().expect("utf8 clean root");

    let bad_lease_id = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(!bad_lease_id.status.success(), "traversal lease-id must fail closed");

    let bad_replay_id = try_run_molten(&[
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
        &valid_digest,
        "--ticket",
        "blob1234",
        "--now-ms",
        "1000",
    ])
    .expect("spawn molten binary");
    assert!(!bad_replay_id.status.success(), "traversal replay-id must fail closed");

    let bad_evict = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        clean_str,
        "--host",
        "aspen1",
        "--plan-digest",
        &valid_digest,
        "--evict",
        "/nix/store/../etc/passwd",
        "--now-ms",
        "1000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!bad_evict.status.success(), "traversal evict path must fail closed");

    // 7. Mismatched lease filename stem (`a.preserves` containing `lease_id: "b"`) fails closed.
    let mismatch_root = tmp.path().join("lease-mismatch");
    let leases_dir = mismatch_root.join("mantle-coord").join("leases");
    std::fs::create_dir_all(&leases_dir).expect("create leases dir");
    let bad_stem_lease = molten::mantle_coord::MantleGcLease {
        schema: String::from(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA),
        lease_id: String::from("b"),
        host: String::from("aspen1"),
        pinned_store_paths: vec![String::from("/nix/store/aaa")],
        created_at_ms: 1000,
        expires_at_ms: 5000,
    };
    let bad_stem_env = molten::mantle_coord::encode_gc_lease_envelope(&bad_stem_lease).expect("seal lease");
    std::fs::write(leases_dir.join("a.preserves"), bad_stem_env.canonical_bytes()).expect("write mismatched lease");
    let mismatch_check = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        mismatch_root.to_str().expect("utf8 mismatch root"),
        "--host",
        "aspen1",
        "--plan-digest",
        &valid_digest,
        "--evict",
        "/nix/store/zzz",
        "--now-ms",
        "2000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!mismatch_check.status.success(), "mismatched lease filename stem must fail closed");
}

#[test]
fn cli_b3_prefix_host_fence_validation_and_receipt_before_fence_ordering() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let raw_plan_digest = hex_digest("mantle-store-gc-plan-b3");
    let b3_plan_digest = format!("b3:{raw_plan_digest}");
    let double_b3_plan_digest = format!("b3:b3:{raw_plan_digest}");
    let upper_b3_plan_digest = format!("b3:{}", raw_plan_digest.to_uppercase());

    // 1. `gc-plan-check` accepts single optional `b3:` prefix and normalizes to 64 lowercase hex.
    let b3_root = tmp.path().join("b3-state");
    let b3_str = b3_root.to_str().expect("utf8 b3 root");
    let b3_allow = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        b3_str,
        "--host",
        "britton-desktop",
        "--plan-digest",
        &b3_plan_digest,
        "--evict",
        "/nix/store/zzz-reclaimable",
        "--now-ms",
        "1000",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(
        b3_allow.status.success(),
        "single b3: prefix on --plan-digest should succeed: stderr={}",
        String::from_utf8_lossy(&b3_allow.stderr)
    );
    let b3_json: serde_json::Value = serde_json::from_slice(&b3_allow.stdout).expect("parse b3 allow json");
    assert_eq!(b3_json["result"]["decision"], serde_json::json!("allow"));
    assert_eq!(b3_json["result"]["plan_digest_blake3"], serde_json::json!(raw_plan_digest));
    assert_eq!(b3_json["result"]["generation_fence"], serde_json::json!(1));

    // Double `b3:b3:`, bare `b3:`, and uppercase `b3:<UPPER>` MUST fail closed.
    for bad_digest in [double_b3_plan_digest.as_str(), "b3:", upper_b3_plan_digest.as_str()] {
        let denied = try_run_molten(&[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            b3_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            bad_digest,
            "--evict",
            "/nix/store/zzz-reclaimable",
            "--now-ms",
            "2000",
            "--json",
        ])
        .expect("spawn molten binary");
        assert!(!denied.status.success(), "bad --plan-digest `{bad_digest}` must fail closed");
    }

    // `replay-record` also accepts single `b3:` prefix on `--bundle-blake3` and rejects `b3:b3:`.
    let raw_bundle = hex_digest("replay-bundle-b3");
    let b3_bundle = format!("b3:{raw_bundle}");
    let double_b3_bundle = format!("b3:b3:{raw_bundle}");
    let rec_ok = try_run_molten(&[
        "mantle-coord",
        "replay-record",
        "--state-root",
        b3_str,
        "--replay-id",
        "b3-replay-1",
        "--schema",
        "aspen.mantle.flake-replay-index-entry.v1",
        "--host",
        "britton-desktop",
        "--repo",
        "OnixResearch/mantle",
        "--rev",
        "abc1234",
        "--target",
        ".#ci",
        "--bundle-blake3",
        &b3_bundle,
        "--ticket",
        "blob123456",
        "--now-ms",
        "3000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(
        rec_ok.status.success(),
        "single b3: prefix on --bundle-blake3 should succeed: stderr={}",
        String::from_utf8_lossy(&rec_ok.stderr)
    );
    let rec_json: serde_json::Value = serde_json::from_slice(&rec_ok.stdout).expect("parse rec json");
    assert_eq!(rec_json["record"]["bundle_blake3"], serde_json::json!(raw_bundle));

    let rec_bad = try_run_molten(&[
        "mantle-coord",
        "replay-record",
        "--state-root",
        b3_str,
        "--replay-id",
        "b3-replay-2",
        "--schema",
        "aspen.mantle.flake-replay-index-entry.v1",
        "--host",
        "britton-desktop",
        "--repo",
        "OnixResearch/mantle",
        "--rev",
        "abc1234",
        "--target",
        ".#ci",
        "--bundle-blake3",
        &double_b3_bundle,
        "--ticket",
        "blob123456",
        "--now-ms",
        "3000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!rec_bad.status.success(), "double b3:b3: on --bundle-blake3 must fail closed");

    // 2. Host GC fence file fail-closed validation (host mismatch, corrupt bytes, zero fence, invalid
    //    last_plan_digest_blake3, invalid last_decision_digest_blake3, and legacy JSON rejection).
    let valid_decision = hex_digest("valid-decision-digest");
    let seal_fence_env = |host: &str, fence: u64, plan_hex: &str, dec_hex: &str| -> Vec<u8> {
        let payload = molten_preserves_core::model::PackedValue::symbol_record("mantle-gc-host-fence-v1", vec![
            molten_preserves_core::model::PackedValue::string("aspen.mantle.gc-host-fence.v1"),
            molten_preserves_core::model::PackedValue::string(host),
            molten_preserves_core::model::PackedValue::from(fence),
            molten_preserves_core::model::PackedValue::string(plan_hex),
            molten_preserves_core::model::PackedValue::string(dec_hex),
            molten_preserves_core::model::PackedValue::from(1000_u64),
        ]);
        molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
            "aspen.mantle.gc-host-fence.v1",
            molten::mantle_coord::MANTLE_COORD_ENVELOPE_DOMAIN,
            payload,
        )
        .expect("seal fence")
        .to_canonical_bytes()
    };
    let fence_cases: [(&str, &str, Vec<u8>); 6] = [
        (
            "host-mismatch",
            "aspen1.preserves",
            seal_fence_env("other-host", 1, &raw_plan_digest, &valid_decision),
        ),
        ("corrupt-bytes", "aspen1.preserves", b"{not valid preserves".to_vec()),
        ("zero-fence", "aspen1.preserves", seal_fence_env("aspen1", 0, &raw_plan_digest, &valid_decision)),
        ("bad-plan-digest", "aspen1.preserves", seal_fence_env("aspen1", 2, "not-64-hex", &valid_decision)),
        ("bad-decision-digest", "aspen1.preserves", seal_fence_env("aspen1", 2, &raw_plan_digest, "DEAD")),
        ("legacy-json-fence", "aspen1.json", br#"{"schema":"aspen.mantle.gc-host-fence.v1"}"#.to_vec()),
    ];

    for (label, filename, body) in fence_cases {
        let case_root = tmp.path().join(format!("fence-{label}"));
        let fences_dir = case_root.join("mantle-coord").join("gc-fences");
        std::fs::create_dir_all(&fences_dir).expect("create fences dir");
        std::fs::write(fences_dir.join(filename), body).expect("write bad fence");

        let out = try_run_molten(&[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            case_root.to_str().expect("utf8 case root"),
            "--host",
            "aspen1",
            "--plan-digest",
            &raw_plan_digest,
            "--evict",
            "/nix/store/zzz",
            "--now-ms",
            "2000",
            "--json",
        ])
        .expect("spawn molten binary");
        assert!(!out.status.success(), "bad host fence case `{label}` must fail closed");
    }

    // 3. Receipt-before-fence ordering: a symlinked receipt target MUST fail closed without writing or
    //    advancing `gc-fences/<host>.preserves`.
    let order_root = tmp.path().join("receipt-order");
    let order_str = order_root.to_str().expect("utf8 order root");
    // Dry-run without `--claim` to get the deterministic `decision_digest_blake3`.
    let preview = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        order_str,
        "--host",
        "aspen2",
        "--plan-digest",
        &raw_plan_digest,
        "--evict",
        "/nix/store/zzz-order",
        "--now-ms",
        "4000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(preview.status.success());
    let preview_json: serde_json::Value = serde_json::from_slice(&preview.stdout).expect("parse preview");
    let expected_digest = preview_json["result"]["decision_digest_blake3"].as_str().expect("digest str");

    let receipts_dir = order_root.join("mantle-coord").join("gc-receipts");
    std::fs::create_dir_all(&receipts_dir).expect("create receipts dir");
    let decoy = tmp.path().join("receipt-decoy.preserves");
    std::fs::write(&decoy, b"{}").expect("write decoy");
    rustix::fs::symlink(&decoy, receipts_dir.join(format!("{expected_digest}.preserves")))
        .expect("create receipt symlink");

    let claimed_fail = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        order_str,
        "--host",
        "aspen2",
        "--plan-digest",
        &raw_plan_digest,
        "--evict",
        "/nix/store/zzz-order",
        "--now-ms",
        "4000",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!claimed_fail.status.success(), "symlinked receipt target must fail closed");
    assert!(
        !order_root.join("mantle-coord").join("gc-fences").join("aspen2.preserves").exists(),
        "failed receipt write must never create or bump host GC fence"
    );
}

// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]
#[test]
fn cli_mantle_coord_fails_closed_on_stale_fence_mutated_payload_and_legacy_json() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_root = tmp.path().join("v2-coord-fail-closed");
    let state_str = state_root.to_str().expect("utf8 state root");
    let plan_1 = hex_digest("plan-v2-1");
    let plan_2 = hex_digest("plan-v2-2");

    // 1. Advance host fence from 0 -> 1 -> 2 via two claimed GC checks.
    for (digest, now_ms) in [(&plan_1, "1000"), (&plan_2, "2000")] {
        let ok = try_run_molten(&[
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
        ])
        .expect("spawn molten binary");
        assert!(ok.status.success(), "claim failed: {}", String::from_utf8_lossy(&ok.stderr));
    }

    // 2. Submitting a stale `--generation-fence 1` when current fence is 2 MUST fail closed.
    let stale_fence = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "aspen1",
        "--plan-digest",
        &plan_2,
        "--evict",
        "/nix/store/zzz-reclaimable",
        "--now-ms",
        "3000",
        "--generation-fence",
        "1",
        "--claim",
        "--json",
    ])
    .expect("spawn molten binary");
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

    // 3. Pin a lease and mutate a byte in its canonical `.preserves` envelope -> fails closed.
    let pin = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(pin.status.success());
    let lease_path = state_root.join("mantle-coord").join("leases").join("lease-tamper-1.preserves");
    let orig_lease = std::fs::read(&lease_path).expect("read lease env");
    let mut mutated_lease = orig_lease.clone();
    let mid = mutated_lease.len() / 2;
    mutated_lease[mid] ^= 0x55;
    std::fs::write(&lease_path, &mutated_lease).expect("write mutated lease");
    let mutated_lease_check = try_run_molten(&[
        "mantle-coord",
        "gc-plan-check",
        "--state-root",
        state_str,
        "--host",
        "aspen1",
        "--plan-digest",
        &plan_2,
        "--evict",
        "/nix/store/zzz-reclaimable",
        "--now-ms",
        "3000",
        "--json",
    ])
    .expect("spawn molten binary");
    assert!(!mutated_lease_check.status.success(), "mutated lease v2 envelope must fail closed");
    std::fs::write(&lease_path, &orig_lease).expect("restore lease");

    // 4. Record a flake-replay entry and append a trailing byte -> `replay-list` fails closed.
    let bundle = hex_digest("replay-tamper");
    let rec = try_run_molten(&[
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
    ])
    .expect("spawn molten binary");
    assert!(rec.status.success());
    let replay_path = state_root.join("mantle-coord").join("replays").join("replay-tamper-1.preserves");
    let mut replay_trailing = std::fs::read(&replay_path).expect("read replay env");
    replay_trailing.push(0x00);
    std::fs::write(&replay_path, &replay_trailing).expect("write trailing replay env");
    let replay_list_fail = try_run_molten(&["mantle-coord", "replay-list", "--state-root", state_str, "--json"])
        .expect("spawn molten binary");
    assert!(!replay_list_fail.status.success(), "trailing bytes on replay v2 envelope must fail closed");
}
