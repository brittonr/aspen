#![forbid(unsafe_code)]

//! Integration tests for `molten contract export --format json [--check]` and the checked-in
//! BLAKE3-pinned `contracts/molten-cli-contract.v1.json` manifest.
// r[verify molten.contracts.locked_cli_and_json_export]

use std::path::PathBuf;
use std::process::Command;

fn molten_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_molten"))
}

fn aspen_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_aspen"))
}

fn locked_contract_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../contracts/molten-cli-contract.v1.json")
        .canonicalize()
        .expect("checked-in contracts/molten-cli-contract.v1.json")
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn locked_cli_contract_passes_check_is_deterministic_and_covers_required_surfaces() {
    let contract_path = locked_contract_path();

    // 1. `molten contract export --format json --check` passes on checked-in contract.
    let check_molten = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&contract_path)
        .output()
        .expect("run molten contract export --check");
    assert!(
        check_molten.status.success(),
        "molten contract --check failed: {}",
        String::from_utf8_lossy(&check_molten.stderr)
    );
    let check_stdout = String::from_utf8_lossy(&check_molten.stdout);
    assert!(check_stdout.contains("contract check ok schema=molten.cli-contract.v1"));

    // 2. `aspen policy contract export --format json --check` passes identically.
    let check_aspen = Command::new(aspen_bin())
        .args(["policy", "contract", "export", "--format", "json", "--check", "--path"])
        .arg(&contract_path)
        .output()
        .expect("run aspen policy contract export --check");
    assert!(
        check_aspen.status.success(),
        "aspen policy contract --check failed: {}",
        String::from_utf8_lossy(&check_aspen.stderr)
    );

    // 3. Export is byte-for-byte deterministic and contains zero host-local path leaks.
    let export_a = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json"])
        .output()
        .expect("first export");
    let export_b = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json"])
        .output()
        .expect("second export");
    assert!(export_a.status.success() && export_b.status.success());
    assert_eq!(export_a.stdout, export_b.stdout, "contract export must be byte-for-byte deterministic");

    let checked_in = std::fs::read(&contract_path).expect("read locked contract");
    assert_eq!(export_a.stdout, checked_in, "stdout export must match checked-in contract byte-for-byte");

    let text = String::from_utf8(checked_in).expect("UTF-8 contract");
    assert!(!text.contains("/home/"), "locked contract must not leak host-local /home/ paths");

    let doc: serde_json::Value = serde_json::from_str(&text).expect("parse locked contract json");
    assert_eq!(doc["schema"], molten_cli::MOLTEN_CLI_CONTRACT_SCHEMA);
    assert_eq!(doc["envelope_encoding"], "kamacite-preserves-packed-canonical-v2");
    assert_eq!(doc["hash_algorithm"], "blake3");

    let digest = doc["contract_blake3"].as_str().expect("contract_blake3 string");
    assert_eq!(digest.len(), 64);
    assert!(
        digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "contract_blake3 must be canonical 64 lowercase hex chars"
    );

    // Confirm all four required operational surfaces plus node/runtime ops and both binaries exist.
    for surface in [
        "rising-tide",
        "mantle-coord",
        "source-gate-trust",
        "fabric-time",
        "node-runtime-ops",
    ] {
        assert!(doc["payload"]["surfaces"][surface].is_object(), "missing surface `{surface}`");
    }
    assert_eq!(doc["payload"]["binaries"]["aspen"]["top_level_count"], 10);
    assert!(doc["payload"]["binaries"]["molten"]["subcommands"]["rising-tide"].is_object());
    assert!(doc["payload"]["binaries"]["molten"]["subcommands"]["mantle-coord"].is_object());
    assert!(doc["payload"]["binaries"]["molten"]["subcommands"]["fabric-time"].is_object());
    assert!(
        doc["payload"]["binaries"]["molten"]["subcommands"]["node"]["subcommands"]["seal-mantle-trust"].is_object()
    );
    assert!(doc["payload"]["exit_codes"]["0"].is_object());
    assert!(doc["payload"]["exit_codes"]["1"].is_object());
    assert!(doc["payload"]["exit_codes"]["2"].is_object());
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn contract_check_fails_closed_on_flag_subcommand_schema_and_digest_drift() {
    let dir = tempfile::tempdir().expect("tempdir");
    let baseline: serde_json::Value =
        serde_json::from_slice(&std::fs::read(locked_contract_path()).expect("read checked-in contract"))
            .expect("parse baseline");

    // Case 1: Unrecorded flag rename on `molten mantle-coord gc-plan-check`.
    let mut flag_drift = baseline.clone();
    let gc_args = flag_drift["payload"]["binaries"]["molten"]["subcommands"]["mantle-coord"]["subcommands"]
        ["gc-plan-check"]["args"]
        .as_object_mut()
        .expect("gc-plan-check args");
    let moved = gc_args.remove("--plan-digest").expect("remove --plan-digest");
    gc_args.insert(String::from("--plan-hash-renamed"), moved);
    let flag_path = dir.path().join("flag-drift.json");
    std::fs::write(&flag_path, serde_json::to_vec_pretty(&flag_drift).expect("json")).expect("write");

    let flag_out = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&flag_path)
        .output()
        .expect("check flag drift");
    assert!(!flag_out.status.success(), "flag drift must fail closed");
    let flag_err = String::from_utf8_lossy(&flag_out.stderr);
    assert!(
        flag_err.contains("mantle-coord gc-plan-check") && flag_err.contains("--plan-digest"),
        "expected exact subcommand/flag diff in stderr, got: {flag_err}"
    );

    // Case 2: Removed subcommand on `molten rising-tide`.
    let mut subcmd_drift = baseline.clone();
    subcmd_drift["payload"]["binaries"]["molten"]["subcommands"]["rising-tide"]["subcommands"]
        .as_object_mut()
        .expect("rising-tide subcommands")
        .remove("promote-check")
        .expect("remove promote-check");
    let subcmd_path = dir.path().join("subcmd-drift.json");
    std::fs::write(&subcmd_path, serde_json::to_vec_pretty(&subcmd_drift).expect("json")).expect("write");

    let subcmd_out = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&subcmd_path)
        .output()
        .expect("check subcmd drift");
    assert!(!subcmd_out.status.success(), "subcommand drift must fail closed");
    let subcmd_err = String::from_utf8_lossy(&subcmd_out.stderr);
    assert!(
        subcmd_err.contains("rising-tide promote-check"),
        "expected exact subcommand diff in stderr, got: {subcmd_err}"
    );

    // Case 3: Envelope schema drift on `source-gate-trust`.
    let mut schema_drift = baseline.clone();
    schema_drift["payload"]["surfaces"]["source-gate-trust"]["envelope_schemas"]["mantle_trust"]["schema_id"] =
        serde_json::Value::String(String::from("mutated-trust-schema-v99"));
    let schema_path = dir.path().join("schema-drift.json");
    std::fs::write(&schema_path, serde_json::to_vec_pretty(&schema_drift).expect("json")).expect("write");

    let schema_out = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&schema_path)
        .output()
        .expect("check schema drift");
    assert!(!schema_out.status.success(), "envelope schema drift must fail closed");
    assert!(String::from_utf8_lossy(&schema_out.stderr).contains("source-gate-trust.envelope_schemas.mantle_trust"));

    // Case 4: Non-canonical uppercase BLAKE3 digest fails closed.
    let mut digest_drift = baseline;
    let upper = digest_drift["contract_blake3"].as_str().expect("digest").to_ascii_uppercase();
    digest_drift["contract_blake3"] = serde_json::Value::String(upper);
    let digest_path = dir.path().join("digest-drift.json");
    std::fs::write(&digest_path, serde_json::to_vec_pretty(&digest_drift).expect("json")).expect("write");

    let digest_out = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&digest_path)
        .output()
        .expect("check digest drift");
    assert!(!digest_out.status.success(), "non-canonical uppercase digest must fail closed");
    assert!(String::from_utf8_lossy(&digest_out.stderr).contains("non-canonical digest"));

    // Case 5: Missing contract file fails closed.
    let missing_out = Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(dir.path().join("missing-contract.json"))
        .output()
        .expect("check missing contract");
    assert!(!missing_out.status.success(), "missing contract file must fail closed");
}
