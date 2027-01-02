#![forbid(unsafe_code)]

//! Integration tests for `molten contract export --format json [--check]` and the checked-in
//! BLAKE3-pinned `contracts/molten-cli-contract.v1.json` manifest.
// r[verify molten.contracts.locked_cli_and_json_export]

mod livekeys;
mod negative;

pub(crate) fn molten_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_molten"))
}

pub(crate) fn aspen_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_aspen"))
}

pub(crate) fn locked_contract_path() -> std::io::Result<std::path::PathBuf> {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../contracts/molten-cli-contract.v1.json")
        .canonicalize()
}

fn assert_cli_checks_and_determinism(contract_path: &std::path::Path) -> Result<serde_json::Value, String> {
    let check_molten = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(contract_path)
        .output()
        .map_err(|err| format!("run molten contract export --check: {err}"))?;
    assert!(
        check_molten.status.success(),
        "molten contract --check failed: {}",
        String::from_utf8_lossy(&check_molten.stderr)
    );
    assert!(String::from_utf8_lossy(&check_molten.stdout).contains("contract check ok schema=molten.cli-contract.v1"));

    let check_aspen = std::process::Command::new(aspen_bin())
        .args(["policy", "contract", "export", "--format", "json", "--check", "--path"])
        .arg(contract_path)
        .output()
        .map_err(|err| format!("run aspen policy contract export --check: {err}"))?;
    assert!(
        check_aspen.status.success(),
        "aspen policy contract --check failed: {}",
        String::from_utf8_lossy(&check_aspen.stderr)
    );

    let export_a = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json"])
        .output()
        .map_err(|err| format!("first export: {err}"))?;
    let export_b = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json"])
        .output()
        .map_err(|err| format!("second export: {err}"))?;
    assert!(export_a.status.success(), "first contract export failed");
    assert!(export_b.status.success(), "second contract export failed");
    assert_eq!(export_a.stdout, export_b.stdout, "contract export must be byte-for-byte deterministic");

    let checked_in = std::fs::read(contract_path).map_err(|err| format!("read locked contract: {err}"))?;
    assert_eq!(export_a.stdout, checked_in, "stdout export must match checked-in contract byte-for-byte");
    let text = String::from_utf8(checked_in).map_err(|err| format!("UTF-8 contract: {err}"))?;
    assert!(!text.contains("/home/"), "locked contract must not leak host-local /home/ paths");
    serde_json::from_str(&text).map_err(|err| format!("parse locked contract json: {err}"))
}

fn assert_honest_encodings_and_surfaces(doc: &serde_json::Value) -> Result<(), String> {
    assert_eq!(doc["schema"], molten_cli::manifest::MOLTEN_CLI_CONTRACT_SCHEMA);
    assert_eq!(doc["envelope_encoding"], molten_cli::manifest::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING);
    assert_eq!(doc["hash_algorithm"], "blake3");

    let non_claims = doc["non_claims"].as_array().ok_or("top-level non_claims array")?;
    assert!(!non_claims.is_empty(), "locked contract must carry explicit non_claims");
    let joined_non_claims: String =
        non_claims.iter().filter_map(serde_json::Value::as_str).collect::<Vec<_>>().join(" ");
    for expected in [
        "kamacite-preserves-packed-canonical-v2",
        "preserves-text-v1",
        "legacy-json-v1",
    ] {
        assert!(joined_non_claims.contains(expected), "top-level non_claims must mention {expected}");
    }

    let digest = doc["contract_blake3"].as_str().ok_or("contract_blake3 string")?;
    assert_eq!(digest.len(), 64);
    assert!(digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));

    for (surface, expected_encoding) in [
        ("rising-tide", molten_cli::manifest::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        ("mantle-coord", molten_cli::manifest::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        ("source-gate-trust", molten_cli::manifest::CURRENT_JSON_ENVELOPE_ENCODING),
        ("fabric-time", molten_cli::manifest::CURRENT_PRESERVES_TEXT_ENCODING),
        ("node-runtime-ops", molten_cli::manifest::CURRENT_JSON_ENVELOPE_ENCODING),
    ] {
        assert!(doc["payload"]["surfaces"][surface].is_object(), "missing surface `{surface}`");
        assert_eq!(doc["payload"]["surfaces"][surface]["envelope_encoding"], expected_encoding);
        let surface_nc = doc["payload"]["surfaces"][surface]["non_claims"]
            .as_array()
            .ok_or_else(|| format!("surface `{surface}` non_claims"))?;
        assert!(!surface_nc.is_empty());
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
    Ok(())
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn locked_cli_contract_passes_check_is_deterministic_and_declares_honest_encodings() {
    let contract_path = locked_contract_path().expect("checked-in contracts/molten-cli-contract.v1.json");
    let doc = assert_cli_checks_and_determinism(&contract_path).expect("cli checks and determinism");
    assert_honest_encodings_and_surfaces(&doc).expect("honest encodings and surfaces");
}
