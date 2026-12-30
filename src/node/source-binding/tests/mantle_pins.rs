#[test]
fn mantle_v2_rejects_deleted_and_one_byte_tampered_npkg_files() {
    // Case 1: Deleting a pinned .npkg file causes admission to FAIL CLOSED.
    let deleted = super::MantleFixture::new("mantle-v2-deleted-npkg", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&deleted.seal_for_selected()).expect("serialize trust");
    let trusted_keys = deleted.trusted_pubkeys();
    std::fs::remove_file(deleted.ca_dir.join(super::FIXTURE_BUNDLES[0])).expect("delete pinned npkg");
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &trust_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &deleted.fs(),
        )
        .expect_err("deleting a pinned .npkg file must fail closed")
    );
    assert!(err.contains(super::FIXTURE_BUNDLES[0]), "{err}");

    // Case 2: Flipping 1 byte in a pinned .npkg file causes admission to FAIL CLOSED.
    let tampered = super::MantleFixture::new("mantle-v2-tampered-npkg", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&tampered.seal_for_selected()).expect("serialize trust");
    let trusted_keys = tampered.trusted_pubkeys();
    let target_npkg = tampered.ca_dir.join(super::FIXTURE_BUNDLES[1]);
    let mut npkg_bytes = std::fs::read(&target_npkg).expect("read npkg");
    let last = npkg_bytes.len() - 1;
    npkg_bytes[last] ^= 0x01;
    std::fs::write(&target_npkg, &npkg_bytes).expect("write tampered npkg");
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &trust_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &tampered.fs(),
        )
        .expect_err("flipping 1 byte in a pinned .npkg file must fail closed")
    );
    assert!(err.contains("BLAKE3 digest mismatch"), "{err}");

    // Case 3: seal_mantle_trust_paths also fails closed when a pinned .npkg is tampered.
    super::super::mantle::seal_mantle_trust_paths(
        "britton-mac-pro",
        &tampered.bin_file,
        &tampered.ca_dir,
        &tampered.signing_key,
    )
    .expect_err("sealing with tampered .npkg on disk must fail closed");
}

#[test]
fn mantle_v2_rejects_npkg_path_traversal_symlinks_dev_ci_lms_and_bad_pins_bundles() {
    // Path traversal, slashes, hidden names, and non-.npkg names in bundles[].filename fail closed.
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
            "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [
                { "filename": bad_name, "blake3": dummy_hash }
            ],
        });
        std::fs::write(&fixture.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write pins");
        let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
        let trusted_keys = fixture.trusted_pubkeys();
        super::super::mantle::admission::admit_measured_with_fs(
            &trust_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err(&format!("bad bundle filename '{bad_name}' must fail closed"));
    }

    // Symlinked .npkg file inside CA dir fails closed (O_NOFOLLOW).
    let symlink_fixture = super::MantleFixture::new("mantle-v2-symlink-npkg", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize trust");
    let trusted_keys = symlink_fixture.trusted_pubkeys();
    let pinned_path = symlink_fixture.ca_dir.join(super::FIXTURE_BUNDLES[0]);
    let relocated = symlink_fixture.ca_dir.join("real-target.npkg");
    std::fs::rename(&pinned_path, &relocated).expect("move npkg");
    std::os::unix::fs::symlink(&relocated, &pinned_path).expect("symlink npkg");
    super::super::mantle::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &symlink_fixture.fs(),
    )
    .expect_err("symlinked .npkg file must fail closed");

    // Empty bundles array fails closed.
    let empty_bundles = serde_json::json!({
        "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [],
    });
    super::super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&empty_bundles).expect("serialize"))
        .expect_err("empty bundles array must fail closed");

    // Duplicate bundle filename fails closed.
    let valid_hash = blake3::hash(b"dup").to_hex().to_string();
    let dup_bundles = serde_json::json!({
        "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [
            { "filename": "dup.npkg", "blake3": valid_hash },
            { "filename": "dup.npkg", "blake3": valid_hash },
        ],
    });
    let dup_err = format!(
        "{:?}",
        super::super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&dup_bundles).expect("serialize"))
            .expect_err("duplicate bundle filename must fail closed")
    );
    assert!(dup_err.contains("duplicate"), "{dup_err}");

    // Known real CI dev LMS pubkey BLAKE3 and other dev/placeholder digests fail closed (both
    // top-level and per-bundle).
    let zero_hex = "0".repeat(64);
    let dev_hash = blake3::hash(b"dev").to_hex().to_string();
    let empty_hash = blake3::hash(b"").to_hex().to_string();
    for bad_lms in [
        super::super::mantle::DEV_CI_LMS_PUBKEY_BLAKE3_HEX,
        "dev",
        "dev-lms-key",
        zero_hex.as_str(),
        dev_hash.as_str(),
        empty_hash.as_str(),
    ] {
        let top_level = serde_json::json!({
            "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": bad_lms,
            "bundles": [
                { "filename": "ok.npkg", "blake3": valid_hash }
            ],
        });
        super::super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&top_level).expect("serialize"))
            .expect_err(&format!("top-level dev/CI lms_pubkey_blake3 '{bad_lms}' must fail closed"));

        let per_bundle = serde_json::json!({
            "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [
                { "filename": "ok.npkg", "blake3": valid_hash, "lms_pubkey_blake3": bad_lms }
            ],
        });
        super::super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&per_bundle).expect("serialize"))
            .expect_err(&format!("per-bundle dev/CI lms_pubkey_blake3 '{bad_lms}' must fail closed"));
    }
}

#[test]
fn mantle_v2_rejects_invalid_pins_manifest_symlink_and_oversized_pins() {
    // Low kernel count (< 32) rejected even when signed cleanly.
    let low_kernels = super::MantleFixture::new("mantle-v2-low-kernels", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let sample_hash = blake3::hash(&super::build_valid_npkg_v3(b"low", 2)).to_hex().to_string();
    let bad_pins = serde_json::json!({
        "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 31,
        "bundles": [{ "filename": super::FIXTURE_BUNDLES[0], "blake3": sample_hash }],
    });
    std::fs::write(&low_kernels.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&low_kernels.seal_for_selected()).expect("serialize");
    let low_keys = low_kernels.trusted_pubkeys();
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &trust_bytes,
            super::super::Measurement::SelectedOutput,
            &low_keys,
            &low_kernels.fs(),
        )
        .expect_err("total_dual_isa_kernels < 32 must fail closed")
    );
    assert!(err.contains("below minimum"), "{err}");

    // Wrong schema rejected even when signed cleanly.
    let bad_schema = super::MantleFixture::new("mantle-v2-bad-pins-schema", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let wrong_pins = serde_json::json!({
        "schema": "noble-fleet-tcb-wrong/v0",
        "total_dual_isa_kernels": 64,
        "bundles": [{ "filename": super::FIXTURE_BUNDLES[0], "blake3": sample_hash }],
    });
    std::fs::write(&bad_schema.pins_file, serde_json::to_vec(&wrong_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&bad_schema.seal_for_selected()).expect("serialize");
    let bad_schema_keys = bad_schema.trusted_pubkeys();
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &trust_bytes,
            super::super::Measurement::SelectedOutput,
            &bad_schema_keys,
            &bad_schema.fs(),
        )
        .expect_err("wrong fleet-tcb-pins.json schema must fail closed")
    );
    assert!(err.contains("unsupported fleet-tcb-pins.json schema"), "{err}");

    // Symlink fleet-tcb-pins.json rejected (O_NOFOLLOW).
    let symlink_fixture = super::MantleFixture::new("mantle-v2-symlink-pins", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize");
    let symlink_keys = symlink_fixture.trusted_pubkeys();
    let target = symlink_fixture.ca_dir.join("real-pins.json");
    std::fs::rename(&symlink_fixture.pins_file, &target).expect("move pins");
    std::os::unix::fs::symlink(&target, &symlink_fixture.pins_file).expect("symlink pins");
    super::super::mantle::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::SelectedOutput,
        &symlink_keys,
        &symlink_fixture.fs(),
    )
    .expect_err("symlinked fleet-tcb-pins.json must fail closed");

    // Oversized fleet-tcb-pins.json (> 1 MiB) rejected.
    let oversized_fixture =
        super::MantleFixture::new("mantle-v2-oversized-pins", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let oversized_pad = "x".repeat(1_048_576);
    let oversized_json = format!(
        r#"{{"schema":"{}","total_dual_isa_kernels":36,"bundles":[],"pad":"{oversized_pad}"}}"#,
        super::super::mantle::FLEET_TCB_PINS_SCHEMA
    );
    std::fs::write(&oversized_fixture.pins_file, oversized_json.as_bytes()).expect("write oversized pins");
    let oversized_trust = serde_json::to_vec(&oversized_fixture.seal_for_selected()).expect("serialize");
    let oversized_keys = oversized_fixture.trusted_pubkeys();
    super::super::mantle::admission::admit_measured_with_fs(
        &oversized_trust,
        super::super::Measurement::SelectedOutput,
        &oversized_keys,
        &oversized_fixture.fs(),
    )
    .expect_err("oversized fleet-tcb-pins.json (> 1 MiB) must fail closed");

    let upper_fixture = super::MantleFixture::new("mantle-v2-upper-hex", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let upper_keys = upper_fixture.trusted_pubkeys();

    // Empty host and NUL-byte host rejected.
    for bad_host in ["", "britton\0mac"] {
        let mut bad_host_trust = upper_fixture.seal_for_selected();
        bad_host_trust.host = bad_host.to_owned();
        let bad_host_bytes = serde_json::to_vec(&bad_host_trust).expect("serialize");
        super::super::mantle::admission::admit_measured_with_fs(
            &bad_host_bytes,
            super::super::Measurement::SelectedOutput,
            &upper_keys,
            &upper_fixture.fs(),
        )
        .expect_err("empty or NUL host must fail closed");
    }

    // Uppercase hex rejected.
    let mut upper_trust = upper_fixture.seal_for_selected();
    upper_trust.molten_bin_blake3 = upper_trust.molten_bin_blake3.to_ascii_uppercase();
    let upper_bytes = serde_json::to_vec(&upper_trust).expect("serialize");
    super::super::mantle::admission::admit_measured_with_fs(
        &upper_bytes,
        super::super::Measurement::SelectedOutput,
        &upper_keys,
        &upper_fixture.fs(),
    )
    .expect_err("uppercase hex must fail closed");
}
