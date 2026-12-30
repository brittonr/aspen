//! Pins manifest, symlink, path-traversal, dev-CI LMS key, and oversized-file rejection tests.

fn admit_selected_err(fixture: &super::MantleFixture, trust_bytes: &[u8], expect_msg: &str) -> String {
    let trusted_keys = fixture.trusted_pubkeys();
    format!(
        "{:?}",
        super::super::crown::admission::admit_measured_with_fs(
            trust_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err(expect_msg)
    )
}

#[test]
fn mantle_v2_rejects_deleted_and_one_byte_tampered_npkg_files() {
    let deleted = super::MantleFixture::new("mantle-v2-deleted-npkg", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&deleted.seal_for_selected()).expect("serialize trust");
    std::fs::remove_file(deleted.ca_dir.join(super::FIXTURE_BUNDLES[0])).expect("delete pinned npkg");
    let err = admit_selected_err(&deleted, &trust_bytes, "deleting a pinned .npkg file must fail closed");
    assert!(err.contains(super::FIXTURE_BUNDLES[0]), "{err}");

    let tampered = super::MantleFixture::new("mantle-v2-tampered-npkg", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&tampered.seal_for_selected()).expect("serialize trust");
    let target_npkg = tampered.ca_dir.join(super::FIXTURE_BUNDLES[1]);
    let mut npkg_bytes = std::fs::read(&target_npkg).expect("read npkg");
    let last = npkg_bytes.len() - 1;
    npkg_bytes[last] ^= 0x01;
    std::fs::write(&target_npkg, &npkg_bytes).expect("write tampered npkg");
    let err = admit_selected_err(&tampered, &trust_bytes, "flipping 1 byte in a pinned .npkg file must fail closed");
    assert!(err.contains("BLAKE3 digest mismatch"), "{err}");

    super::super::crown::seal_mantle_trust_paths(
        "britton-mac-pro",
        &tampered.bin_file,
        &tampered.ca_dir,
        &tampered.signing_key,
    )
    .expect_err("sealing with tampered .npkg on disk must fail closed");
}

fn assert_dev_ci_lms_pubkeys_rejected(valid_hash: &str) {
    let zero_hex = "0".repeat(64);
    let dev_hash = blake3::hash(b"dev").to_hex().to_string();
    let empty_hash = blake3::hash(b"").to_hex().to_string();
    for bad_lms in [
        super::super::crown::DEV_CI_LMS_PUBKEY_BLAKE3_HEX,
        "dev",
        "dev-lms-key",
        zero_hex.as_str(),
        dev_hash.as_str(),
        empty_hash.as_str(),
    ] {
        let top_level = serde_json::json!({
            "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": bad_lms,
            "bundles": [{ "filename": "ok.npkg", "blake3": valid_hash }],
        });
        super::super::crown::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&top_level).expect("serialize"))
            .expect_err(&format!("top-level dev/CI lms_pubkey_blake3 '{bad_lms}' must fail closed"));

        let per_bundle = serde_json::json!({
            "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [{ "filename": "ok.npkg", "blake3": valid_hash, "lms_pubkey_blake3": bad_lms }],
        });
        super::super::crown::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&per_bundle).expect("serialize"))
            .expect_err(&format!("per-bundle dev/CI lms_pubkey_blake3 '{bad_lms}' must fail closed"));
    }
}

#[test]
fn mantle_v2_rejects_npkg_path_traversal_symlinks_dev_ci_lms_and_bad_pins_bundles() {
    for bad_name in [
        "../evil.npkg",
        "subdir/evil.npkg",
        "/etc/evil.npkg",
        "evil\\win.npkg",
        ".hidden.npkg",
        ".npkg",
        "kernel.bin",
        "bad..name.npkg",
        "has\0nul.npkg",
    ] {
        let fixture = super::MantleFixture::new("mantle-v2-bad-bundle-name", super::NIX_BIN_PATH, super::NIX_CA_DIR);
        let dummy_hash = blake3::hash(b"dummy").to_hex().to_string();
        let bad_pins = serde_json::json!({
            "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [{ "filename": bad_name, "blake3": dummy_hash }],
        });
        std::fs::write(&fixture.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write pins");
        let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
        let _err = admit_selected_err(&fixture, &trust_bytes, &format!("bad bundle filename '{bad_name}' must fail"));
    }

    let symlink_fixture = super::MantleFixture::new("mantle-v2-symlink-npkg", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize trust");
    let pinned_path = symlink_fixture.ca_dir.join(super::FIXTURE_BUNDLES[0]);
    let relocated = symlink_fixture.ca_dir.join("real-target.npkg");
    std::fs::rename(&pinned_path, &relocated).expect("move npkg");
    std::os::unix::fs::symlink(&relocated, &pinned_path).expect("symlink npkg");
    let _err = admit_selected_err(&symlink_fixture, &trust_bytes, "symlinked .npkg file must fail closed");

    let empty_bundles = serde_json::json!({
        "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [],
    });
    super::super::crown::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&empty_bundles).expect("serialize"))
        .expect_err("empty bundles array must fail closed");

    let valid_hash = blake3::hash(b"dup").to_hex().to_string();
    let dup_bundles = serde_json::json!({
        "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [
            { "filename": "dup.npkg", "blake3": valid_hash },
            { "filename": "dup.npkg", "blake3": valid_hash },
        ],
    });
    let dup_err = format!(
        "{:?}",
        super::super::crown::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&dup_bundles).expect("serialize"))
            .expect_err("duplicate bundle filename must fail closed")
    );
    assert!(dup_err.contains("duplicate"), "{dup_err}");
    assert_dev_ci_lms_pubkeys_rejected(&valid_hash);
}

fn assert_host_and_upper_hex_rejected() {
    let upper_fixture = super::MantleFixture::new("mantle-v2-upper-hex", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    for bad_host in ["", "britton\0mac"] {
        let mut bad_host_trust = upper_fixture.seal_for_selected();
        bad_host_trust.host = bad_host.to_owned();
        let bad_host_bytes = serde_json::to_vec(&bad_host_trust).expect("serialize");
        let _err = admit_selected_err(&upper_fixture, &bad_host_bytes, "empty or NUL host must fail closed");
    }
    let mut upper_trust = upper_fixture.seal_for_selected();
    upper_trust.molten_bin_blake3 = upper_trust.molten_bin_blake3.to_ascii_uppercase();
    let upper_bytes = serde_json::to_vec(&upper_trust).expect("serialize");
    let _err = admit_selected_err(&upper_fixture, &upper_bytes, "uppercase hex must fail closed");
}

#[test]
fn mantle_v2_rejects_invalid_pins_manifest_symlink_and_oversized_pins() {
    let sample_hash = blake3::hash(&super::pkgbuild::build_valid_npkg_v3(b"low", 2)).to_hex().to_string();

    let low_kernels = super::MantleFixture::new("mantle-v2-low-kernels", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let bad_pins = serde_json::json!({
        "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 31,
        "bundles": [{ "filename": super::FIXTURE_BUNDLES[0], "blake3": sample_hash }],
    });
    std::fs::write(&low_kernels.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&low_kernels.seal_for_selected()).expect("serialize");
    let err = admit_selected_err(&low_kernels, &trust_bytes, "total_dual_isa_kernels < 32 must fail closed");
    assert!(err.contains("below minimum"), "{err}");

    let bad_schema = super::MantleFixture::new("mantle-v2-bad-pins-schema", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let wrong_pins = serde_json::json!({
        "schema": "noble-fleet-tcb-wrong/v0",
        "total_dual_isa_kernels": 64,
        "bundles": [{ "filename": super::FIXTURE_BUNDLES[0], "blake3": sample_hash }],
    });
    std::fs::write(&bad_schema.pins_file, serde_json::to_vec(&wrong_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&bad_schema.seal_for_selected()).expect("serialize");
    let err = admit_selected_err(&bad_schema, &trust_bytes, "wrong fleet-tcb-pins.json schema must fail closed");
    assert!(err.contains("unsupported fleet-tcb-pins.json schema"), "{err}");

    let symlink_fixture = super::MantleFixture::new("mantle-v2-symlink-pins", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize");
    let target = symlink_fixture.ca_dir.join("real-pins.json");
    std::fs::rename(&symlink_fixture.pins_file, &target).expect("move pins");
    std::os::unix::fs::symlink(&target, &symlink_fixture.pins_file).expect("symlink pins");
    let _err = admit_selected_err(&symlink_fixture, &trust_bytes, "symlinked fleet-tcb-pins.json must fail closed");

    let oversized_fixture =
        super::MantleFixture::new("mantle-v2-oversized-pins", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let oversized_pad = "x".repeat(1_048_576);
    let oversized_json = format!(
        r#"{{"schema":"{}","total_dual_isa_kernels":36,"bundles":[],"pad":"{oversized_pad}"}}"#,
        super::super::crown::FLEET_TCB_PINS_SCHEMA
    );
    std::fs::write(&oversized_fixture.pins_file, oversized_json.as_bytes()).expect("write oversized pins");
    let oversized_trust = serde_json::to_vec(&oversized_fixture.seal_for_selected()).expect("serialize");
    let _err = admit_selected_err(&oversized_fixture, &oversized_trust, "oversized fleet-tcb-pins.json must fail");

    assert_host_and_upper_hex_rejected();
}
