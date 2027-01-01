//! Tamper, key-mismatch, path-traversal, and dual-generation rollback tests for Mantle v2 JSON.

fn admit_selected_err(fixture: &super::MantleFixture, bytes: &[u8], expect_msg: &str) -> String {
    let trusted_keys = fixture.trusted_pubkeys();
    format!(
        "{:?}",
        super::super::crown::admission::admit_measured_with_fs(
            bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err(expect_msg)
    )
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_signature_hex() {
    let fixture = super::MantleFixture::new("mantle-v2-bad-sig", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    trust.signature_hex = super::flip_first_bit_hex(&trust.signature_hex);
    let bytes = serde_json::to_vec(&trust).expect("serialize tampered trust");
    let err = admit_selected_err(&fixture, &bytes, "1-bit signature tamper must fail closed");
    assert!(err.contains("signature"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_fleet_tcb_pins_on_disk() {
    let fixture = super::MantleFixture::new("mantle-v2-tampered-pins", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");

    let mut pins_on_disk = std::fs::read(&fixture.pins_file).expect("read pins");
    let pos = pins_on_disk
        .windows(b"fixture-a".len())
        .position(|window| window == b"fixture-a")
        .expect("find fixture-a")
        + b"fixture-".len();
    pins_on_disk[pos] ^= 0x01;
    std::fs::write(&fixture.pins_file, &pins_on_disk).expect("write tampered pins");

    let err = admit_selected_err(&fixture, &bytes, "1-bit tamper in fleet-tcb-pins.json on disk must fail closed");
    assert!(err.contains("fleet-tcb-pins.json BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_runtime_bin_blake3_and_binary_mismatch() {
    let fixture = super::MantleFixture::new("mantle-v2-tampered-bin", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trusted_keys = fixture.trusted_pubkeys();

    let mut tampered_json = fixture.seal_for_selected();
    tampered_json.molten_bin_blake3 = super::flip_first_bit_hex(&tampered_json.molten_bin_blake3);
    let bytes = serde_json::to_vec(&tampered_json).expect("serialize");
    let _err = admit_selected_err(&fixture, &bytes, "tampered molten_bin_blake3 in JSON must fail closed");

    let valid_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize");
    let mut bin_bytes = std::fs::read(&fixture.bin_file).expect("read binary");
    bin_bytes[0] ^= 0x01;
    std::fs::write(&fixture.bin_file, &bin_bytes).expect("write tampered binary");
    let err = admit_selected_err(&fixture, &valid_bytes, "1-bit tamper in selected binary on disk must fail closed");
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");

    let err = format!(
        "{:?}",
        super::super::crown::admission::admit_measured_with_fs(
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
    let mut value = serde_json::to_value(fixture.seal_for_selected()).expect("to_value");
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

    let err_unpinned = admit_selected_err(&fixture, &bytes, "unpinned wrong ed25519_public_key must fail closed");
    assert!(err_unpinned.contains("pinned operator allowlist"), "{err_unpinned}");

    let mut both_pinned = fixture.trusted_pubkeys();
    both_pinned.push(other_pubkey);
    let err_sig = format!(
        "{:?}",
        super::super::crown::admission::admit_measured_with_fs(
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
        let _err = admit_selected_err(&fixture, &bytes, &format!("bad molten_bin_path {bad_bin} must fail closed"));
    }
}

struct LegacyDualGen {
    fixture: super::MantleFixture,
    gen_a_store_path: &'static str,
    gen_b_store_path: &'static str,
    bin_gen_a: std::path::PathBuf,
    bin_gen_b: std::path::PathBuf,
    bin_gen_c: std::path::PathBuf,
    hash_a: blake3::Hash,
    hash_b: blake3::Hash,
    hash_c: blake3::Hash,
}

fn setup_legacy_dual_generation() -> LegacyDualGen {
    let fixture = super::MantleFixture::new("mantle-v2-dual-gen-rollback", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let bin_gen_a = fixture.bin_file.with_file_name("molten-gen-a");
    let bin_gen_b = fixture.bin_file.with_file_name("molten-gen-b");
    let bin_gen_c = fixture.bin_file.with_file_name("molten-gen-c-unsealed");
    let (bytes_a, bytes_b, bytes_c) = (
        b"\x7fELF\x02\x01\x01\x00molten-generation-A",
        b"\x7fELF\x02\x01\x01\x00molten-generation-B",
        b"\x7fELF\x02\x01\x01\x00molten-generation-C",
    );
    std::fs::write(&bin_gen_a, bytes_a).expect("write gen A");
    std::fs::write(&bin_gen_b, bytes_b).expect("write gen B");
    std::fs::write(&bin_gen_c, bytes_c).expect("write gen C");
    let (hash_a, hash_b, hash_c) = (blake3::hash(bytes_a), blake3::hash(bytes_b), blake3::hash(bytes_c));
    let pins_hash = blake3::hash(&std::fs::read(&fixture.pins_file).expect("read pins"));
    let gen_a_store_path = "/nix/store/11111111111111111111111111111111-molten-gen-a/bin/molten";
    let gen_b_store_path = "/nix/store/22222222222222222222222222222222-molten-gen-b/bin/molten";
    let seal = |path: &str, hash: blake3::Hash| {
        super::super::crown::seal_mantle_trust_from_digests(
            &super::super::crown::TrustDigestInputs {
                host: "aspen1",
                molten_bin_path: path,
                molten_bin_hash: hash,
                fleet_tcb_ca_dir: &fixture.store_ca_dir,
                fleet_tcb_pins_hash: pins_hash,
            },
            &fixture.signing_key,
        )
        .expect("seal generation")
    };
    let (trust_a, trust_b) = (seal(gen_a_store_path, hash_a), seal(gen_b_store_path, hash_b));
    let (gen_a_file, gen_b_file) = (
        super::super::crown::generation_keyed_trust_filename(hash_a),
        super::super::crown::generation_keyed_trust_filename(hash_b),
    );
    assert_ne!(gen_a_file, gen_b_file);
    std::fs::write(
        fixture.root_path.join(super::super::crown::SOURCE_GATE_TRUST_FILE),
        serde_json::to_vec_pretty(&trust_b).expect("ser B"),
    )
    .expect("write primary B");
    std::fs::write(fixture.root_path.join(&gen_a_file), serde_json::to_vec_pretty(&trust_a).expect("ser A"))
        .expect("write companion A");
    std::fs::write(fixture.root_path.join(&gen_b_file), serde_json::to_vec_pretty(&trust_b).expect("ser B"))
        .expect("write companion B");
    LegacyDualGen {
        fixture,
        gen_a_store_path,
        gen_b_store_path,
        bin_gen_a,
        bin_gen_b,
        bin_gen_c,
        hash_a,
        hash_b,
        hash_c,
    }
}

#[test]
fn mantle_v2_dual_generation_source_gate_trust_seals_coexist_on_rollback() {
    let setup = setup_legacy_dual_generation();
    let trusted_keys = setup.fixture.trusted_pubkeys();
    let root = crate::node_state::DirectoryRoot::open(&setup.fixture.root_path).expect("open root");
    let dirs = std::collections::BTreeMap::from([(
        std::path::PathBuf::from(&setup.fixture.store_ca_dir),
        setup.fixture.ca_dir.clone(),
    )]);

    let fs_b = super::MappedMantleFs {
        dirs: dirs.clone(),
        bins: std::collections::BTreeMap::from([(std::path::PathBuf::from(setup.gen_b_store_path), setup.bin_gen_b)]),
    };
    let admitted_b = super::super::crown::admission::admit_root_with_generation_fallback(
        &root,
        Some(setup.hash_b),
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_b,
    )
    .expect("Gen B admits via primary source-gate-trust.json");
    assert!(!admitted_b.gate_ref.is_empty());

    let fs_a = super::MappedMantleFs {
        dirs: dirs.clone(),
        bins: std::collections::BTreeMap::from([
            (std::path::PathBuf::from(setup.gen_b_store_path), setup.bin_gen_a.clone()),
            (std::path::PathBuf::from(setup.gen_a_store_path), setup.bin_gen_a),
        ]),
    };
    let admitted_a = super::super::crown::admission::admit_root_with_generation_fallback(
        &root,
        Some(setup.hash_a),
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_a,
    )
    .expect("rolled-back Gen A admits via generation-keyed companion seal");
    assert_ne!(admitted_a.binding_ref, admitted_b.binding_ref);

    let fs_c = super::MappedMantleFs {
        dirs,
        bins: std::collections::BTreeMap::from([(std::path::PathBuf::from(setup.gen_b_store_path), setup.bin_gen_c)]),
    };
    super::super::crown::admission::admit_root_with_generation_fallback(
        &root,
        Some(setup.hash_c),
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_c,
    )
    .expect_err("unsealed Gen C must fail closed");
}
