#[test]
fn mantle_v2_rejects_one_bit_tamper_in_signature_hex() {
    let fixture = super::MantleFixture::new("mantle-v2-bad-sig", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    trust.signature_hex = super::flip_first_bit_hex(&trust.signature_hex);
    let bytes = serde_json::to_vec(&trust).expect("serialize tampered trust");
    let trusted_keys = fixture.trusted_pubkeys();
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("1-bit signature tamper must fail closed")
    );
    assert!(err.contains("signature"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_fleet_tcb_pins_on_disk() {
    let fixture = super::MantleFixture::new("mantle-v2-tampered-pins", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust = fixture.seal_for_selected();
    let bytes = serde_json::to_vec(&trust).expect("serialize trust");
    let trusted_keys = fixture.trusted_pubkeys();

    // Flip 1 bit in `"fixture-a"` -> `"fixture-`"` (0x61 ^ 0x01) keeping valid JSON, schema, and kernel
    // count.
    let mut pins_on_disk = std::fs::read(&fixture.pins_file).expect("read pins");
    let pos = pins_on_disk
        .windows(b"fixture-a".len())
        .position(|window| window == b"fixture-a")
        .expect("find fixture-a")
        + b"fixture-".len();
    pins_on_disk[pos] ^= 0x01;
    std::fs::write(&fixture.pins_file, &pins_on_disk).expect("write tampered pins");

    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("1-bit tamper in fleet-tcb-pins.json on disk must fail closed")
    );
    assert!(err.contains("fleet-tcb-pins.json BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_molten_bin_blake3_and_binary_mismatch() {
    let fixture = super::MantleFixture::new("mantle-v2-tampered-bin", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trusted_keys = fixture.trusted_pubkeys();

    // Case 1: 1-bit tamper in molten_bin_blake3 in JSON without re-signing.
    let mut tampered_json = fixture.seal_for_selected();
    tampered_json.molten_bin_blake3 = super::flip_first_bit_hex(&tampered_json.molten_bin_blake3);
    let bytes = serde_json::to_vec(&tampered_json).expect("serialize");
    super::super::mantle::admission::admit_measured_with_fs(
        &bytes,
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect_err("tampered molten_bin_blake3 in JSON must fail closed");

    // Case 2: validly signed trust, then 1-bit tamper in binary bytes on disk.
    let valid_trust = fixture.seal_for_selected();
    let valid_bytes = serde_json::to_vec(&valid_trust).expect("serialize");
    let mut bin_bytes = std::fs::read(&fixture.bin_file).expect("read binary");
    bin_bytes[0] ^= 0x01;
    std::fs::write(&fixture.bin_file, &bin_bytes).expect("write tampered binary");
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &valid_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("1-bit tamper in selected binary on disk must fail closed")
    );
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");

    // Case 3: CurrentProcess mismatch against fixture binary hash.
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &valid_bytes,
            super::super::Measurement::CurrentProcess,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("executing process mismatch must fail closed")
    );
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_unknown_field_in_trust_json() {
    let fixture = super::MantleFixture::new("mantle-v2-unknown-field", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust = fixture.seal_for_selected();
    let mut value = serde_json::to_value(&trust).expect("to_value");
    value
        .as_object_mut()
        .expect("object")
        .insert("unexpected_field".to_owned(), serde_json::json!(true));
    let bytes = serde_json::to_vec(&value).expect("serialize");
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &bytes).expect("write trust");

    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open root");
    let err = format!(
        "{:?}",
        super::super::admission::load_measured(&root, super::super::Measurement::SelectedOutput)
            .expect_err("unknown field must fail closed")
    );
    assert!(err.contains("unknown field"), "{err}");
}

#[test]
fn mantle_v2_rejects_wrong_ed25519_public_key_both_unpinned_and_pinned() {
    let fixture = super::MantleFixture::new("mantle-v2-wrong-pubkey", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    let other_key = ed25519_dalek::SigningKey::from_bytes(&[0x99; 32]);
    let other_pubkey = hex::encode(other_key.verifying_key().to_bytes());
    trust.ed25519_public_key = other_pubkey.clone();
    let bytes = serde_json::to_vec(&trust).expect("serialize");

    // Case 1: other_pubkey is NOT in pinned allowlist -> rejected by allowlist.
    let err_unpinned = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &bytes,
            super::super::Measurement::SelectedOutput,
            &fixture.trusted_pubkeys(),
            &fixture.fs(),
        )
        .expect_err("unpinned wrong ed25519_public_key must fail closed")
    );
    assert!(err_unpinned.contains("pinned operator allowlist"), "{err_unpinned}");

    // Case 2: other_pubkey IS pinned alongside the signer, but signature was made by signing_key ->
    // rejected by Ed25519 verification.
    let mut both_pinned = fixture.trusted_pubkeys();
    both_pinned.push(other_pubkey);
    let err_sig = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &bytes,
            super::super::Measurement::SelectedOutput,
            &both_pinned,
            &fixture.fs(),
        )
        .expect_err("pinned wrong ed25519_public_key must fail signature verification")
    );
    assert!(err_sig.contains("signature"), "{err_sig}");
}

#[test]
fn mantle_v2_rejects_path_traversal_and_non_store_paths() {
    let fixture = super::MantleFixture::new("mantle-v2-traversal", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let base = fixture.seal_for_selected();
    let trusted_keys = fixture.trusted_pubkeys();

    for bad_ca in [
        "/nix/store/bbbb-noble-fleet-tcb/../evil",
        "/mantle/store/../etc",
        "/tmp/noble-fleet-tcb",
        "relative/fleet-tcb",
        "/nix/store/bbbb-noble-fleet-tcb/",
        "/nix/store/./bbbb-noble-fleet-tcb",
    ] {
        let mut trust = base.clone();
        trust.fleet_tcb_ca_dir = bad_ca.to_owned();
        let bytes = serde_json::to_vec(&trust).expect("serialize");
        std::fs::write(fixture.root_path.join("source-gate-trust.json"), &bytes).expect("write trust");
        let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open root");
        super::super::admission::load_measured(&root, super::super::Measurement::SelectedOutput)
            .expect_err(&format!("bad fleet_tcb_ca_dir {bad_ca} must fail closed"));
    }

    for bad_bin in ["/nix/store/aaaa-molten/../bin/molten", "/usr/bin/molten", "/tmp/molten"] {
        let mut trust = base.clone();
        trust.molten_bin_path = bad_bin.to_owned();
        let bytes = serde_json::to_vec(&trust).expect("serialize");
        super::super::mantle::admission::admit_measured_with_fs(
            &bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err(&format!("bad molten_bin_path {bad_bin} must fail closed"));
    }
}

#[test]
fn mantle_v2_dual_generation_source_gate_trust_seals_coexist_on_rollback() {
    let fixture = super::MantleFixture::new("mantle-v2-dual-gen-rollback", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trusted_keys = fixture.trusted_pubkeys();

    // Generation A (previous generation) vs Generation B (newly deployed generation).
    let bin_gen_a = fixture.bin_file.with_file_name("molten-gen-a");
    let bin_gen_b = fixture.bin_file.with_file_name("molten-gen-b");
    let bin_gen_c = fixture.bin_file.with_file_name("molten-gen-c-unsealed");
    std::fs::write(&bin_gen_a, b"\x7fELF\x02\x01\x01\x00molten-generation-A").expect("write gen A");
    std::fs::write(&bin_gen_b, b"\x7fELF\x02\x01\x01\x00molten-generation-B").expect("write gen B");
    std::fs::write(&bin_gen_c, b"\x7fELF\x02\x01\x01\x00molten-generation-C").expect("write gen C");

    let hash_a = blake3::hash(b"\x7fELF\x02\x01\x01\x00molten-generation-A");
    let hash_b = blake3::hash(b"\x7fELF\x02\x01\x01\x00molten-generation-B");
    let hash_c = blake3::hash(b"\x7fELF\x02\x01\x01\x00molten-generation-C");
    let pins_hash = blake3::hash(&std::fs::read(&fixture.pins_file).expect("read pins"));

    let gen_a_store_path = "/nix/store/11111111111111111111111111111111-molten-gen-a/bin/molten";
    let gen_b_store_path = "/nix/store/22222222222222222222222222222222-molten-gen-b/bin/molten";
    let trust_a = super::super::mantle::seal_mantle_trust_from_digests(
        &super::super::mantle::TrustDigestInputs {
            host: "aspen1",
            molten_bin_path: gen_a_store_path,
            molten_bin_hash: hash_a,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_hash: pins_hash,
        },
        &fixture.signing_key,
    )
    .expect("seal gen A");
    let trust_b = super::super::mantle::seal_mantle_trust_from_digests(
        &super::super::mantle::TrustDigestInputs {
            host: "aspen1",
            molten_bin_path: gen_b_store_path,
            molten_bin_hash: hash_b,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_hash: pins_hash,
        },
        &fixture.signing_key,
    )
    .expect("seal gen B");

    // Primary `source-gate-trust.json` points to Gen B; companion generation-keyed files exist for
    // both Gen A and Gen B in the same state root.
    let gen_a_file = super::super::mantle::generation_keyed_trust_filename(hash_a);
    let gen_b_file = super::super::mantle::generation_keyed_trust_filename(hash_b);
    assert_ne!(gen_a_file, gen_b_file);
    std::fs::write(
        fixture.root_path.join(super::super::mantle::SOURCE_GATE_TRUST_FILE),
        serde_json::to_vec_pretty(&trust_b).expect("ser B"),
    )
    .expect("write primary B");
    std::fs::write(fixture.root_path.join(&gen_a_file), serde_json::to_vec_pretty(&trust_a).expect("ser A"))
        .expect("write companion A");
    std::fs::write(fixture.root_path.join(&gen_b_file), serde_json::to_vec_pretty(&trust_b).expect("ser B"))
        .expect("write companion B");

    let root = crate::node_state::DirectoryRoot::open(&fixture.root_path).expect("open root");

    // Helper FS mapping a single running binary path per generation check.
    let mut dirs = std::collections::BTreeMap::new();
    dirs.insert(std::path::PathBuf::from(&fixture.store_ca_dir), fixture.ca_dir.clone());

    // 1. Running Gen B admits directly via `source-gate-trust.json`.
    let mut bins_b = std::collections::BTreeMap::new();
    bins_b.insert(std::path::PathBuf::from(gen_b_store_path), bin_gen_b.clone());
    let fs_b = super::MappedMantleFs {
        dirs: dirs.clone(),
        bins: bins_b,
    };
    let admitted_b = super::super::mantle::admission::admit_root_with_generation_fallback(
        &root,
        Some(hash_b),
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_b,
    )
    .expect("Gen B admits via primary source-gate-trust.json");
    assert!(!admitted_b.gate_ref.is_empty());

    // 2. Rolled back to Gen A: primary `source-gate-trust.json` fails binary mismatch against Gen A, so
    //    fallback seamlessly admits `source-gate-trust.<genA_prefix16>.json`!
    let mut bins_a = std::collections::BTreeMap::new();
    // Map Gen B path to Gen A bytes (simulating running Gen A binary while primary seal names Gen B),
    // and map Gen A path to Gen A bytes so companion seal verifies exact Gen A digest.
    bins_a.insert(std::path::PathBuf::from(gen_b_store_path), bin_gen_a.clone());
    bins_a.insert(std::path::PathBuf::from(gen_a_store_path), bin_gen_a);
    let fs_a = super::MappedMantleFs {
        dirs: dirs.clone(),
        bins: bins_a,
    };
    let admitted_a = super::super::mantle::admission::admit_root_with_generation_fallback(
        &root,
        Some(hash_a),
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_a,
    )
    .expect("rolled-back Gen A admits via generation-keyed companion seal");
    assert_ne!(admitted_a.binding_ref, admitted_b.binding_ref);

    // 3. Unsealed Gen C still fails closed!
    let mut bins_c = std::collections::BTreeMap::new();
    bins_c.insert(std::path::PathBuf::from(gen_b_store_path), bin_gen_c);
    let fs_c = super::MappedMantleFs { dirs, bins: bins_c };
    super::super::mantle::admission::admit_root_with_generation_fallback(
        &root,
        Some(hash_c),
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_c,
    )
    .expect_err("unsealed Gen C must fail closed");
}
