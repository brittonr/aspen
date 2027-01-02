//! Dual-generation rollback and explicit legacy JSON rollback-gate tests for daemon v2.

struct DualGenSetup {
    fixture: super::V2Fixture,
    pinned_set: molten_authority_shell::noble_admit::PinnedTrustRootSet,
    gen_a_path: &'static str,
    gen_b_path: &'static str,
    bin_gen_a: std::path::PathBuf,
    bin_gen_b: std::path::PathBuf,
    bin_gen_c: std::path::PathBuf,
    hash_a: blake3::Hash,
    hash_b: blake3::Hash,
    hash_c: blake3::Hash,
}

fn setup_dual_generation_fixture() -> DualGenSetup {
    let fixture = super::V2Fixture::new("daemon-v2-rollback").expect("create fixture");
    let operator_key = super::compiled_operator_key();
    let pinned_set =
        molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(super::compiled_operator_anchors())
            .expect("compiled operator root set");
    let bin_gen_a = fixture.bin_file.with_file_name("molten-v2-gen-a");
    let bin_gen_b = fixture.bin_file.with_file_name("molten-v2-gen-b");
    let bin_gen_c = fixture.bin_file.with_file_name("molten-v2-gen-c-unsealed");
    let (bytes_a, bytes_b, bytes_c) = (
        b"\x7fELF\x02\x01\x01\x00molten-v2-generation-A",
        b"\x7fELF\x02\x01\x01\x00molten-v2-generation-B",
        b"\x7fELF\x02\x01\x01\x00molten-v2-generation-C",
    );
    std::fs::write(&bin_gen_a, bytes_a).expect("write gen A");
    std::fs::write(&bin_gen_b, bytes_b).expect("write gen B");
    std::fs::write(&bin_gen_c, bytes_c).expect("write gen C");
    let (hash_a, hash_b, hash_c) = (blake3::hash(bytes_a), blake3::hash(bytes_b), blake3::hash(bytes_c));

    let gen_a_path = "/nix/store/11111111111111111111111111111111-molten-v2-a/bin/molten";
    let gen_b_path = "/nix/store/22222222222222222222222222222222-molten-v2-b/bin/molten";
    let wire_a = super::seal_v2_for_fixture(&fixture, gen_a_path, hash_a, &operator_key).expect("seal A");
    let wire_b = super::seal_v2_for_fixture(&fixture, gen_b_path, hash_b, &operator_key).expect("seal B");
    let gen_a_v2_file = super::super::generation_keyed_trust_v2_filename(hash_a);
    let gen_b_v2_file = super::super::generation_keyed_trust_v2_filename(hash_b);
    assert_ne!(hash_a, hash_b);
    assert_ne!(gen_a_v2_file, gen_b_v2_file);
    std::fs::write(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE), &wire_b)
        .expect("write primary v2");
    std::fs::write(fixture.root_path.join(&gen_a_v2_file), &wire_a).expect("write companion A v2");
    std::fs::write(fixture.root_path.join(&gen_b_v2_file), &wire_b).expect("write companion B v2");
    DualGenSetup {
        fixture,
        pinned_set,
        gen_a_path,
        gen_b_path,
        bin_gen_a,
        bin_gen_b,
        bin_gen_c,
        hash_a,
        hash_b,
        hash_c,
    }
}

fn assert_explicit_legacy_rollback_gate(
    setup: &DualGenSetup,
    root: &crate::node_state::DirectoryRoot,
    fs_a: &super::MappedV2Fs,
) {
    let gen_a_v2_file = super::super::generation_keyed_trust_v2_filename(setup.hash_a);
    std::fs::remove_file(setup.fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE))
        .expect("remove primary v2");
    std::fs::remove_file(setup.fixture.root_path.join(&gen_a_v2_file)).expect("remove gen A v2");
    let pins_hash = blake3::hash(&std::fs::read(&setup.fixture.pins_file).expect("read pins"));
    let legacy_trust_a = super::super::seal_mantle_trust_from_digests(
        &super::super::TrustDigestInputs {
            host: "aspen-daemon-v2",
            molten_bin_path: setup.gen_a_path,
            molten_bin_hash: setup.hash_a,
            fleet_tcb_ca_dir: &setup.fixture.store_ca_dir,
            fleet_tcb_pins_hash: pins_hash,
        },
        &setup.fixture.legacy_signing_key,
    )
    .expect("seal legacy A");
    let legacy_bytes = serde_json::to_vec_pretty(&legacy_trust_a).expect("serialize legacy A");
    std::fs::write(setup.fixture.root_path.join(super::super::super::types::SOURCE_GATE_TRUST_FILE), &legacy_bytes)
        .expect("write legacy primary");
    std::fs::write(
        setup.fixture.root_path.join(super::super::generation_keyed_trust_filename(setup.hash_a)),
        &legacy_bytes,
    )
    .expect("write legacy companion");

    super::super::admit_root_v2_with_generation_fallback(
        root,
        &super::super::V2FallbackContext {
            current_bin_hash: Some(setup.hash_a),
            measurement: super::super::super::super::Measurement::SelectedOutput,
            pinned_roots: &setup.pinned_set,
            legacy_rollback_keys: None,
        },
        fs_a,
    )
    .expect_err("legacy JSON must fail closed when legacy rollback is disabled");
    let legacy_keys = setup.fixture.legacy_trusted_pubkeys();
    assert!(!legacy_keys.is_empty());
    let admitted = super::super::admit_root_v2_with_generation_fallback(
        root,
        &super::super::V2FallbackContext {
            current_bin_hash: Some(setup.hash_a),
            measurement: super::super::super::super::Measurement::SelectedOutput,
            pinned_roots: &setup.pinned_set,
            legacy_rollback_keys: Some(&legacy_keys),
        },
        fs_a,
    )
    .expect("legacy JSON admits only when explicitly gated for $PREV_GEN rollback");
    assert!(!admitted.binding_ref.is_empty());
}

#[test]
fn daemon_v2_dual_generation_rollback_and_explicit_legacy_json_gate() {
    let setup = setup_dual_generation_fixture();
    let root = crate::node_state::DirectoryRoot::open(&setup.fixture.root_path).expect("open root");
    let dirs = std::collections::BTreeMap::from([(
        std::path::PathBuf::from(&setup.fixture.store_ca_dir),
        setup.fixture.ca_dir.clone(),
    )]);

    let fs_b = super::MappedV2Fs {
        dirs: dirs.clone(),
        bins: std::collections::BTreeMap::from([(std::path::PathBuf::from(setup.gen_b_path), setup.bin_gen_b.clone())]),
    };
    let admitted_b = super::super::admit_root_v2_with_generation_fallback(
        &root,
        &super::super::V2FallbackContext {
            current_bin_hash: Some(setup.hash_b),
            measurement: super::super::super::super::Measurement::SelectedOutput,
            pinned_roots: &setup.pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_b,
    )
    .expect("Gen B admits via primary v2 envelope");

    let fs_a = super::MappedV2Fs {
        dirs: dirs.clone(),
        bins: std::collections::BTreeMap::from([
            (std::path::PathBuf::from(setup.gen_b_path), setup.bin_gen_a.clone()),
            (std::path::PathBuf::from(setup.gen_a_path), setup.bin_gen_a.clone()),
        ]),
    };
    let admitted_a = super::super::admit_root_v2_with_generation_fallback(
        &root,
        &super::super::V2FallbackContext {
            current_bin_hash: Some(setup.hash_a),
            measurement: super::super::super::super::Measurement::SelectedOutput,
            pinned_roots: &setup.pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_a,
    )
    .expect("Gen A admits via companion v2 envelope");
    assert_ne!(admitted_a.binding_ref, admitted_b.binding_ref);

    let fs_c = super::MappedV2Fs {
        dirs,
        bins: std::collections::BTreeMap::from([(std::path::PathBuf::from(setup.gen_b_path), setup.bin_gen_c.clone())]),
    };
    super::super::admit_root_v2_with_generation_fallback(
        &root,
        &super::super::V2FallbackContext {
            current_bin_hash: Some(setup.hash_c),
            measurement: super::super::super::super::Measurement::SelectedOutput,
            pinned_roots: &setup.pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_c,
    )
    .expect_err("unsealed Gen C must fail closed");

    assert_explicit_legacy_rollback_gate(&setup, &root, &fs_a);
}
