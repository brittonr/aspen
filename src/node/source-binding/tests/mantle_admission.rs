#[test]
fn mantle_v2_admits_selected_output_and_current_process_with_zero_nix_and_records_honest_non_claims() {
    for (label, bin_path, ca_dir) in [
        ("mantle-v2-nix-store", super::NIX_BIN_PATH, super::NIX_CA_DIR),
        ("mantle-v2-mantle-store", super::MANTLE_BIN_PATH, super::MANTLE_CA_DIR),
    ] {
        let fixture = super::MantleFixture::new(label, bin_path, ca_dir);
        let trust = fixture.seal_for_selected();
        let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize trust");
        let trusted_keys = fixture.trusted_pubkeys();
        let accepted = super::super::mantle::admission::admit_measured_with_fs(
            &trust_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect("v2-mantle selected-output admission succeeds with pinned key and real 576-byte npkg v3 bundles");

        assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&trust_bytes));
        assert_eq!(accepted.gate_ref, crate::codec::canonical_hash(&accepted.gate_value).expect("gate hash"));
        assert_eq!(
            accepted.validation_ref,
            crate::codec::canonical_hash(&accepted.validation_value).expect("validation hash")
        );
        let validation_text = format!("{:?}", accepted.validation_value);
        assert!(validation_text.contains("node-source-binding-validation-v2"), "{validation_text}");
        assert!(validation_text.contains(super::super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
        assert!(validation_text.contains(super::super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");

        let gate_text = crate::codec::to_text(&accepted.gate_value).expect("render gate value");
        assert!(gate_text.contains("fleet-tcb-npkg-v3-bundle"), "{gate_text}");
        assert!(gate_text.contains(super::FIXTURE_BUNDLES[0]), "{gate_text}");
        assert!(gate_text.contains(super::FIXTURE_BUNDLES[1]), "{gate_text}");
        assert!(gate_text.contains("mantle-source-gate-non-claims-v1"), "{gate_text}");
        assert!(gate_text.contains("<nld1_cic_replayed #f>"), "{gate_text}");
        assert!(gate_text.contains("<lms_signature_verified #f>"), "{gate_text}");
    }

    // CurrentProcess measurement hashes `/proc/self/exe` directly.
    let fixture = super::MantleFixture::new("mantle-v2-current-proc", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize current-process trust");
    let trusted_keys = fixture.trusted_pubkeys();
    let accepted = super::super::mantle::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::CurrentProcess,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("v2-mantle current-process admission succeeds with pinned key");
    let validation_text = format!("{:?}", accepted.validation_value);
    assert!(validation_text.contains(super::super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");
}

#[test]
fn mantle_v2_manifest_supports_field_aliases_and_optional_total_dual_isa_kernels_fallback() {
    let fixture = super::MantleFixture::new("mantle-v2-manifest-aliases", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let b1 = super::build_valid_npkg_v3(b"alias-bundle-1", 32);
    let b2 = super::build_valid_npkg_v3(b"alias-bundle-2", 32);
    std::fs::write(fixture.ca_dir.join("bundle-a.npkg"), &b1).expect("write bundle-a");
    std::fs::write(fixture.ca_dir.join("bundle-b.npkg"), &b2).expect("write bundle-b");

    // Case 1: Omit total_dual_isa_kernels, use field aliases (`file`/`npkg_blake3` and
    // `path`/`artifact_blake3`): 32/2 + 32/2 = 32 >= 32 -> ACCEPTED.
    let aliased_pins = serde_json::json!({
        "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
        "bundles": [
            { "file": "bundle-a.npkg", "npkg_blake3": blake3::hash(&b1).to_hex().as_str() },
            { "path": "bundle-b.npkg", "artifact_blake3": blake3::hash(&b2).to_hex().as_str() },
        ],
    });
    std::fs::write(&fixture.pins_file, serde_json::to_vec(&aliased_pins).expect("serialize")).expect("write pins");
    let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
    let trusted_keys = fixture.trusted_pubkeys();
    super::super::mantle::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("manifest aliases and derived total_dual_isa_kernels >= 32 must be accepted");

    // Case 2: `bundle` alias with omitted total_dual_isa_kernels and only 2 entries (2/2 = 1 < 32)
    // -> FAILS CLOSED.
    let small = super::build_valid_npkg_v3(b"too-few-kernels", 2);
    std::fs::write(fixture.ca_dir.join("small.npkg"), &small).expect("write small");
    let too_few_pins = serde_json::json!({
        "schema": super::super::mantle::FLEET_TCB_PINS_SCHEMA,
        "bundles": [
            { "bundle": "small.npkg", "blake3": blake3::hash(&small).to_hex().as_str() },
        ],
    });
    std::fs::write(&fixture.pins_file, serde_json::to_vec(&too_few_pins).expect("serialize")).expect("write pins");
    let small_trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &small_trust_bytes,
            super::super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("derived dual-ISA kernel count < 32 must fail closed")
    );
    assert!(err.contains("below minimum"), "{err}");
}

#[test]
fn mantle_v2_rejects_self_signed_untrusted_keypair_and_empty_allowlist() {
    let fixture = super::MantleFixture::new("mantle-v2-self-signed", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let pinned_keys = fixture.trusted_pubkeys();

    // Freshly generated attacker keypair signs its own trust JSON cleanly: MUST FAIL CLOSED.
    let attacker_seed = super::super::mantle::generate_ed25519_seed().expect("fresh attacker seed");
    let attacker_key = ed25519_dalek::SigningKey::from_bytes(&attacker_seed);
    assert_ne!(
        attacker_key.verifying_key().to_bytes(),
        fixture.signing_key.verifying_key().to_bytes(),
        "attacker key must differ from pinned operator key"
    );
    let self_signed_trust = fixture.seal_for_selected_with_key(&attacker_key);
    let self_signed_bytes = serde_json::to_vec_pretty(&self_signed_trust).expect("serialize self-signed trust");

    let err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &self_signed_bytes,
            super::super::Measurement::SelectedOutput,
            &pinned_keys,
            &fixture.fs(),
        )
        .expect_err("self-signed untrusted Ed25519 keypair must fail closed")
    );
    assert!(err.contains("pinned operator allowlist"), "{err}");

    // Empty pinned allowlist MUST FAIL CLOSED even for the legitimate operator keypair.
    let legitimate_trust = fixture.seal_for_selected();
    let legitimate_bytes = serde_json::to_vec_pretty(&legitimate_trust).expect("serialize legitimate trust");
    let empty_err = format!(
        "{:?}",
        super::super::mantle::admission::admit_measured_with_fs(
            &legitimate_bytes,
            super::super::Measurement::SelectedOutput,
            &[],
            &fixture.fs(),
        )
        .expect_err("empty pinned allowlist must fail closed")
    );
    assert!(empty_err.contains("non-empty pinned ed25519 public-key allowlist"), "{empty_err}");

    // Live admission::load_measured also rejects a freshly generated self-signed keypair
    // (fails closed when trust roots are missing OR when the key is not pinned).
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &self_signed_bytes)
        .expect("write self-signed trust");
    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open state root");
    super::super::admission::load_measured(&root, super::super::Measurement::SelectedOutput)
        .expect_err("live admission::load_measured must reject self-signed unpinned keypair");

    // Pinned operator keypair IS ACCEPTED.
    super::super::mantle::admission::admit_measured_with_fs(
        &legitimate_bytes,
        super::super::Measurement::SelectedOutput,
        &pinned_keys,
        &fixture.fs(),
    )
    .expect("pinned operator keypair must be accepted");
}

#[test]
fn mantle_v2_operator_trust_roots_env_file_symlink_and_traversal_fail_closed() {
    let workspace = crate::test_support::process_workspace("mantle-v2-trust-roots").expect("isolated workspace");
    let key_a = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[0x11; 32]).verifying_key().to_bytes());
    let key_b = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[0x22; 32]).verifying_key().to_bytes());

    // Valid env list parses multiple keys.
    let parsed_env = super::super::mantle::keys::load_operator_trusted_ed25519_public_keys_from(
        Some(std::ffi::OsString::from(format!("{key_a}, {key_b}"))),
        &workspace.join("nonexistent.json"),
    )
    .expect("valid comma-separated env pubkeys parse");
    assert_eq!(parsed_env, vec![key_a.clone(), key_b.clone()]);

    // Empty env var fails closed even when a valid trust-roots file exists (no silent fallback).
    let roots_file = workspace.join("trusted-source-gate-pubkeys.json");
    let valid_file = serde_json::json!({
        "schema": super::super::mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [key_a],
    });
    std::fs::write(&roots_file, serde_json::to_vec_pretty(&valid_file).expect("serialize roots")).expect("write roots");
    super::super::mantle::keys::load_operator_trusted_ed25519_public_keys_from(
        Some(std::ffi::OsString::from("   ")),
        &roots_file,
    )
    .expect_err("empty env var must fail closed without falling back");

    // Absent env var loads pinned trust-roots regular file.
    let loaded_file = super::super::mantle::keys::load_operator_trusted_ed25519_public_keys_from(None, &roots_file)
        .expect("valid trust-roots file loads");
    assert_eq!(loaded_file, vec![key_a.clone()]);

    // Symlinked trust-roots file MUST FAIL CLOSED (O_NOFOLLOW).
    let symlink_roots = workspace.join("symlink-trusted-pubkeys.json");
    std::os::unix::fs::symlink(&roots_file, &symlink_roots).expect("symlink roots file");
    super::super::mantle::load_trusted_ed25519_public_keys_from_file(&symlink_roots)
        .expect_err("symlinked trust-roots file must fail closed");

    // Symlinked parent directory MUST FAIL CLOSED.
    let real_sub = workspace.join("real-sub");
    std::fs::create_dir_all(&real_sub).expect("create real sub");
    let real_sub_file = real_sub.join("trusted-source-gate-pubkeys.json");
    std::fs::write(&real_sub_file, serde_json::to_vec(&valid_file).expect("serialize")).expect("write");
    let symlink_dir = workspace.join("link-sub");
    std::os::unix::fs::symlink(&real_sub, &symlink_dir).expect("symlink parent dir");
    super::super::mantle::load_trusted_ed25519_public_keys_from_file(
        &symlink_dir.join("trusted-source-gate-pubkeys.json"),
    )
    .expect_err("trust-roots file under symlinked parent directory must fail closed");

    // Symlinked GRANDPARENT directory (`link-grandparent/real-child/trusted-source-gate-pubkeys.json`)
    // MUST FAIL CLOSED (atomic segment-by-segment O_NOFOLLOW walk from `/`).
    let real_grandparent = workspace.join("real-grandparent");
    let real_child = real_grandparent.join("real-child");
    std::fs::create_dir_all(&real_child).expect("create real grandparent/child");
    std::fs::write(
        real_child.join("trusted-source-gate-pubkeys.json"),
        serde_json::to_vec(&valid_file).expect("serialize"),
    )
    .expect("write grandparent child roots");
    let link_grandparent = workspace.join("link-grandparent");
    std::os::unix::fs::symlink(&real_grandparent, &link_grandparent).expect("symlink grandparent dir");
    super::super::mantle::load_trusted_ed25519_public_keys_from_file(
        &link_grandparent.join("real-child").join("trusted-source-gate-pubkeys.json"),
    )
    .expect_err("trust-roots file under symlinked grandparent directory must fail closed");

    // Relative, `..` traversal, `.` curdir, and NUL paths MUST FAIL CLOSED.
    let traversal_path = real_sub.join("../trusted-source-gate-pubkeys.json");
    let curdir_path = workspace.join("./trusted-source-gate-pubkeys.json");
    for bad_path in [
        std::path::PathBuf::from("trusted-source-gate-pubkeys.json"),
        traversal_path,
        curdir_path,
        std::path::PathBuf::from("/etc/molten/bad\0roots.json"),
    ] {
        super::super::mantle::load_trusted_ed25519_public_keys_from_file(&bad_path)
            .expect_err(&format!("bad trust-roots path '{}' must fail closed", bad_path.display()));
    }

    // Missing trust-roots file fails closed.
    super::super::mantle::keys::load_operator_trusted_ed25519_public_keys_from(
        None,
        &workspace.join("missing-roots.json"),
    )
    .expect_err("missing trust-roots file must fail closed");

    // Empty ed25519_public_keys in file fails closed.
    let empty_file = serde_json::json!({
        "schema": super::super::mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [],
    });
    super::super::mantle::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&empty_file).expect("serialize"))
        .expect_err("empty trust-roots JSON must fail closed");

    // Duplicate keys in env or file fail closed.
    super::super::mantle::parse_trusted_ed25519_public_keys_env(&format!("{key_a},{key_a}"))
        .expect_err("duplicate pinned key in env must fail closed");

    // Unknown field or wrong schema in trust-roots JSON fails closed.
    let bad_schema = serde_json::json!({
        "schema": "wrong-schema-v0",
        "ed25519_public_keys": [key_a],
    });
    super::super::mantle::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&bad_schema).expect("serialize"))
        .expect_err("wrong trust-roots schema must fail closed");
    let unknown_field = serde_json::json!({
        "schema": super::super::mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [key_a],
        "extra": true,
    });
    super::super::mantle::parse_trusted_ed25519_public_keys_json(
        &serde_json::to_vec(&unknown_field).expect("serialize"),
    )
    .expect_err("unknown field in trust-roots JSON must fail closed");
}

#[test]
fn mantle_v2_passes_node_init_run_and_live_serve_startup_with_zero_nix() {
    let fixture = super::MantleFixture::new("mantle-v2-node-serve", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    super::super::super::init_local(&super::super::super::InitInput {
        state_root: &fixture.root_path,
        node_id: "node:mantle-zero-nix",
    })
    .expect("node init succeeds");

    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize trust");
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &trust_bytes).expect("write trust file");

    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open state root");
    let trusted_keys = fixture.trusted_pubkeys();
    let accepted = super::super::mantle::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::CurrentProcess,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("v2-mantle admission succeeds");
    let run = super::super::super::lifecycle::running::run_local_with_accepted_for_tests(&root, accepted)
        .expect("node startup with v2-mantle accepted source succeeds");
    assert!(run.startup_ref.starts_with("blake3:"));

    let validation_text = std::fs::read_to_string(fixture.root_path.join("source-binding-validation.preserves"))
        .expect("source-binding-validation.preserves written");
    assert!(validation_text.contains(super::super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    runtime.block_on(async {
        let bound = super::super::super::bind_control_live_listener(&super::super::super::ControlLiveServeInput {
            state_root: &fixture.root_path,
            topic: super::super::super::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_events: 1,
            event_timeout_ms: 50,
            max_requests_per_tick: 1,
            supervisor_policy_value: None,
            bind_addr: None,
        })
        .await
        .expect("live Iroh listener binds cleanly after v2-mantle startup");
        assert!(bound.bound_endpoint_id().starts_with("iroh:"));
        let ticket_text = crate::codec::to_text(bound.live_ticket_value()).expect("encode live ticket");
        assert!(!ticket_text.is_empty());
        let stopped = bound.serve_until(async {}).await.expect("clean immediate shutdown");
        assert!(stopped.is_none());
    });
}
