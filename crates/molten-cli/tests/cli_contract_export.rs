#![forbid(unsafe_code)]

//! Integration tests for `molten contract export --format json [--check]` and the checked-in
//! BLAKE3-pinned `contracts/molten-cli-contract.v1.json` manifest.
// r[verify molten.contracts.locked_cli_and_json_export]

fn molten_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_molten"))
}

fn aspen_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_aspen"))
}

fn locked_contract_path() -> std::io::Result<std::path::PathBuf> {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../contracts/molten-cli-contract.v1.json")
        .canonicalize()
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn locked_cli_contract_passes_check_is_deterministic_and_declares_honest_encodings() {
    let contract_path = locked_contract_path().expect("checked-in contracts/molten-cli-contract.v1.json");

    // 1. `molten contract export --format json --check` passes on checked-in contract.
    let check_molten = std::process::Command::new(molten_bin())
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
    let check_aspen = std::process::Command::new(aspen_bin())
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
    let export_a = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json"])
        .output()
        .expect("first export");
    let export_b = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json"])
        .output()
        .expect("second export");
    assert!(export_a.status.success(), "first contract export failed");
    assert!(export_b.status.success(), "second contract export failed");
    assert_eq!(export_a.stdout, export_b.stdout, "contract export must be byte-for-byte deterministic");

    let checked_in = std::fs::read(&contract_path).expect("read locked contract");
    assert_eq!(export_a.stdout, checked_in, "stdout export must match checked-in contract byte-for-byte");

    let text = String::from_utf8(checked_in).expect("UTF-8 contract");
    assert!(!text.contains("/home/"), "locked contract must not leak host-local /home/ paths");

    let doc: serde_json::Value = serde_json::from_str(&text).expect("parse locked contract json");
    assert_eq!(doc["schema"], molten_cli::MOLTEN_CLI_CONTRACT_SCHEMA);
    assert_eq!(doc["envelope_encoding"], molten_cli::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING);
    assert_eq!(doc["hash_algorithm"], "blake3");

    // Honest non-claims must explicitly distinguish v2 surfaces from remaining legacy/text surfaces.
    let non_claims = doc["non_claims"].as_array().expect("top-level non_claims array");
    assert!(!non_claims.is_empty(), "locked contract must carry explicit non_claims");
    let joined_non_claims: String =
        non_claims.iter().filter_map(serde_json::Value::as_str).collect::<Vec<_>>().join(" ");
    assert!(
        joined_non_claims.contains("kamacite-preserves-packed-canonical-v2"),
        "top-level non_claims must mention kamacite-preserves-packed-canonical-v2: {joined_non_claims}"
    );
    assert!(
        joined_non_claims.contains("preserves-text-v1"),
        "top-level non_claims must mention preserves-text-v1: {joined_non_claims}"
    );
    assert!(
        joined_non_claims.contains("legacy-json-v1"),
        "top-level non_claims must mention legacy-json-v1: {joined_non_claims}"
    );

    let digest = doc["contract_blake3"].as_str().expect("contract_blake3 string");
    assert_eq!(digest.len(), 64);
    assert!(
        digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "contract_blake3 must be canonical 64 lowercase hex chars"
    );

    // Confirm all required operational surfaces, honest per-surface encodings, and both binaries exist.
    for (surface, expected_encoding) in [
        ("rising-tide", molten_cli::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        ("mantle-coord", molten_cli::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        ("source-gate-trust", molten_cli::CURRENT_JSON_ENVELOPE_ENCODING),
        ("fabric-time", molten_cli::CURRENT_PRESERVES_TEXT_ENCODING),
        ("node-runtime-ops", molten_cli::CURRENT_JSON_ENVELOPE_ENCODING),
    ] {
        assert!(doc["payload"]["surfaces"][surface].is_object(), "missing surface `{surface}`");
        assert_eq!(
            doc["payload"]["surfaces"][surface]["envelope_encoding"], expected_encoding,
            "surface `{surface}` must declare its honest current wire encoding"
        );
        assert!(
            !doc["payload"]["surfaces"][surface]["non_claims"].as_array().expect("surface non_claims").is_empty(),
            "surface `{surface}` must declare explicit non_claims"
        );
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
fn envelope_required_fields_track_live_serialized_structs_and_catch_field_renames() {
    let checked_in: serde_json::Value = serde_json::from_slice(
        &std::fs::read(locked_contract_path().expect("checked-in contract path")).expect("read checked-in contract"),
    )
    .expect("parse checked-in contract");

    let hex = "0000000000000000000000000000000000000000000000000000000000000000";
    let real_receipt = molten::rising_tide::RisingTideReceipt {
        schema: String::from(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: String::from("Aspen"),
        git_rev: String::from("0000000000000000000000000000000000000000"),
        host: String::from("test"),
        arch: String::from("x86_64-linux"),
        generation_blake3: String::from(hex),
        provenance_class: molten::rising_tide::RisingTideProvenanceClass::LoopbackUnit,
        status: molten::rising_tide::RisingTideStatus::Verified,
        profile: Some(String::from("p")),
        replay_digest_blake3: Some(String::from(hex)),
        guest_image_closure_digest: Some(String::from(hex)),
        non_claims: vec![String::from("nc")],
        recorded_at_unix_secs: 1,
        fabric_logical_tick: 1,
        ttl_secs: 60,
        signer_key_id: String::from(hex),
        signature_hex: String::from(hex),
    };
    let live_receipt_keys = molten_cli::derive_serialized_object_keys(&real_receipt).expect("derive live keys");
    let contract_receipt_keys: Vec<String> =
        checked_in["payload"]["surfaces"]["rising-tide"]["envelope_schemas"]["receipt"]["required_fields"]
            .as_array()
            .expect("contract receipt fields")
            .iter()
            .map(|value| String::from(value.as_str().expect("field str")))
            .collect();
    assert_eq!(
        contract_receipt_keys, live_receipt_keys,
        "locked contract rising-tide receipt fields must exactly match live serialized RisingTideReceipt keys"
    );

    let real_trust = molten::daemon_core::MantleTrust {
        schema: String::from(molten::daemon_core::MANTLE_TRUST_SCHEMA),
        host: String::from("test"),
        molten_bin_path: String::from("/run/current-system/sw/bin/molten"),
        molten_bin_blake3: String::from(hex),
        fleet_tcb_ca_dir: String::from("/etc/onixos/fleet-tcb-ca-path"),
        fleet_tcb_pins_blake3: String::from(hex),
        ed25519_public_key: String::from(hex),
        signature_hex: String::from(hex),
    };
    let live_trust_keys = molten_cli::derive_serialized_object_keys(&real_trust).expect("derive trust keys");
    let contract_trust_keys: Vec<String> =
        checked_in["payload"]["surfaces"]["source-gate-trust"]["envelope_schemas"]["mantle_trust"]["required_fields"]
            .as_array()
            .expect("contract trust fields")
            .iter()
            .map(|value| String::from(value.as_str().expect("field str")))
            .collect();
    assert_eq!(
        contract_trust_keys, live_trust_keys,
        "locked contract mantle_trust fields must exactly match live serialized MantleTrust keys"
    );

    // Planted negative: simulate a renamed struct field (`signature_hex` -> `signature_hex_v2`)
    // and verify both live key derivation and `check_contract_bytes` fail closed.
    #[derive(serde::Serialize)]
    struct RenamedMantleTrust {
        schema: &'static str,
        host: &'static str,
        molten_bin_path: &'static str,
        molten_bin_blake3: &'static str,
        fleet_tcb_ca_dir: &'static str,
        fleet_tcb_pins_blake3: &'static str,
        ed25519_public_key: &'static str,
        signature_hex_v2: &'static str,
    }
    let mutated_keys = molten_cli::derive_serialized_object_keys(&RenamedMantleTrust {
        schema: molten::daemon_core::MANTLE_TRUST_SCHEMA,
        host: "test",
        molten_bin_path: "/run/current-system/sw/bin/molten",
        molten_bin_blake3: hex,
        fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
        fleet_tcb_pins_blake3: hex,
        ed25519_public_key: hex,
        signature_hex_v2: hex,
    })
    .expect("derive mutated keys");
    assert_ne!(mutated_keys, contract_trust_keys, "renamed struct field must diverge from locked contract");

    let mut drifted = checked_in;
    drifted["payload"]["surfaces"]["source-gate-trust"]["envelope_schemas"]["mantle_trust"]["required_fields"] =
        serde_json::json!(mutated_keys);
    let err = molten_cli::check_contract_bytes(&serde_json::to_vec_pretty(&drifted).expect("json"))
        .expect_err("renamed envelope struct field must fail contract check closed");
    assert!(
        err.to_string().contains("source-gate-trust.envelope_schemas.mantle_trust"),
        "expected envelope schema diff diagnostic, got: {err}"
    );
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn contract_check_fails_closed_on_flag_subcommand_schema_and_digest_drift() {
    let dir = tempfile::tempdir().expect("tempdir");
    let baseline: serde_json::Value = serde_json::from_slice(
        &std::fs::read(locked_contract_path().expect("checked-in contract path")).expect("read checked-in contract"),
    )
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

    let flag_out = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&flag_path)
        .output()
        .expect("check flag drift");
    assert!(!flag_out.status.success(), "flag drift must fail closed");
    let flag_err = String::from_utf8_lossy(&flag_out.stderr);
    assert!(
        flag_err.contains("mantle-coord gc-plan-check"),
        "expected subcommand diff in stderr, got: {flag_err}"
    );
    assert!(flag_err.contains("--plan-digest"), "expected flag diff in stderr, got: {flag_err}");

    // Case 2: Removed subcommand on `molten rising-tide`.
    let mut subcmd_drift = baseline.clone();
    subcmd_drift["payload"]["binaries"]["molten"]["subcommands"]["rising-tide"]["subcommands"]
        .as_object_mut()
        .expect("rising-tide subcommands")
        .remove("promote-check")
        .expect("remove promote-check");
    let subcmd_path = dir.path().join("subcmd-drift.json");
    std::fs::write(&subcmd_path, serde_json::to_vec_pretty(&subcmd_drift).expect("json")).expect("write");

    let subcmd_out = std::process::Command::new(molten_bin())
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

    let schema_out = std::process::Command::new(molten_bin())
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

    let digest_out = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&digest_path)
        .output()
        .expect("check digest drift");
    assert!(!digest_out.status.success(), "non-canonical uppercase digest must fail closed");
    assert!(String::from_utf8_lossy(&digest_out.stderr).contains("non-canonical digest"));

    // Case 5: Missing contract file fails closed.
    let missing_out = std::process::Command::new(molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(dir.path().join("missing-contract.json"))
        .output()
        .expect("check missing contract");
    assert!(!missing_out.status.success(), "missing contract file must fail closed");
}
