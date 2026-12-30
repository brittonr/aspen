//! Positive admission, manifest alias, self-signed denial, and live-serve startup tests.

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
        let accepted = super::super::crown::admission::admit_measured_with_fs(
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
        assert!(validation_text.contains(super::super::crown::MANTLE_TRUST_SCHEMA), "{validation_text}");
        assert!(validation_text.contains(super::super::crown::MANTLE_PRODUCER_PROFILE), "{validation_text}");

        let gate_text = crate::codec::to_text(&accepted.gate_value).expect("render gate value");
        assert!(gate_text.contains("fleet-tcb-npkg-v3-bundle"), "{gate_text}");
        assert!(gate_text.contains(super::FIXTURE_BUNDLES[0]), "{gate_text}");
        assert!(gate_text.contains(super::FIXTURE_BUNDLES[1]), "{gate_text}");
        assert!(gate_text.contains("mantle-source-gate-non-claims-v1"), "{gate_text}");
        assert!(gate_text.contains("<nld1_cic_replayed #f>"), "{gate_text}");
        assert!(gate_text.contains("<lms_signature_verified #f>"), "{gate_text}");
    }

    let fixture = super::MantleFixture::new("mantle-v2-current-proc", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize current-process trust");
    let trusted_keys = fixture.trusted_pubkeys();
    let accepted = super::super::crown::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::CurrentProcess,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("v2-mantle current-process admission succeeds with pinned key");
    let validation_text = format!("{:?}", accepted.validation_value);
    assert!(validation_text.contains(super::super::crown::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::super::crown::MANTLE_PRODUCER_PROFILE), "{validation_text}");
}

#[test]
fn mantle_v2_manifest_supports_field_aliases_and_optional_total_dual_isa_kernels_fallback() {
    let fixture = super::MantleFixture::new("mantle-v2-manifest-aliases", super::NIX_BIN_PATH, super::NIX_CA_DIR);
    let b1 = super::pkgbuild::build_valid_npkg_v3(b"alias-bundle-1", 32);
    let b2 = super::pkgbuild::build_valid_npkg_v3(b"alias-bundle-2", 32);
    std::fs::write(fixture.ca_dir.join("bundle-a.npkg"), &b1).expect("write bundle-a");
    std::fs::write(fixture.ca_dir.join("bundle-b.npkg"), &b2).expect("write bundle-b");

    let aliased_pins = serde_json::json!({
        "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
        "bundles": [
            { "file": "bundle-a.npkg", "npkg_blake3": blake3::hash(&b1).to_hex().as_str() },
            { "path": "bundle-b.npkg", "artifact_blake3": blake3::hash(&b2).to_hex().as_str() },
        ],
    });
    std::fs::write(&fixture.pins_file, serde_json::to_vec(&aliased_pins).expect("serialize")).expect("write pins");
    let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
    let trusted_keys = fixture.trusted_pubkeys();
    super::super::crown::admission::admit_measured_with_fs(
        &trust_bytes,
        super::super::Measurement::SelectedOutput,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("manifest aliases and derived total_dual_isa_kernels >= 32 must be accepted");

    let small = super::pkgbuild::build_valid_npkg_v3(b"too-few-kernels", 2);
    std::fs::write(fixture.ca_dir.join("small.npkg"), &small).expect("write small");
    let too_few_pins = serde_json::json!({
        "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
        "bundles": [
            { "bundle": "small.npkg", "blake3": blake3::hash(&small).to_hex().as_str() },
        ],
    });
    std::fs::write(&fixture.pins_file, serde_json::to_vec(&too_few_pins).expect("serialize")).expect("write pins");
    let small_trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
    let err = format!(
        "{:?}",
        super::super::crown::admission::admit_measured_with_fs(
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

    let attacker_seed = super::super::crown::generate_ed25519_seed().expect("fresh attacker seed");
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
        super::super::crown::admission::admit_measured_with_fs(
            &self_signed_bytes,
            super::super::Measurement::SelectedOutput,
            &pinned_keys,
            &fixture.fs(),
        )
        .expect_err("self-signed untrusted Ed25519 keypair must fail closed")
    );
    assert!(err.contains("pinned operator allowlist"), "{err}");

    let legitimate_trust = fixture.seal_for_selected();
    let legitimate_bytes = serde_json::to_vec_pretty(&legitimate_trust).expect("serialize legitimate trust");
    let empty_err = format!(
        "{:?}",
        super::super::crown::admission::admit_measured_with_fs(
            &legitimate_bytes,
            super::super::Measurement::SelectedOutput,
            &[],
            &fixture.fs(),
        )
        .expect_err("empty pinned allowlist must fail closed")
    );
    assert!(empty_err.contains("non-empty pinned ed25519 public-key allowlist"), "{empty_err}");

    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &self_signed_bytes)
        .expect("write self-signed trust");
    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open state root");
    super::super::admission::load_measured(&root, super::super::Measurement::SelectedOutput)
        .expect_err("live admission::load_measured must reject self-signed unpinned keypair");

    super::super::crown::admission::admit_measured_with_fs(
        &legitimate_bytes,
        super::super::Measurement::SelectedOutput,
        &pinned_keys,
        &fixture.fs(),
    )
    .expect("pinned operator keypair must be accepted");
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
    let accepted = super::super::crown::admission::admit_measured_with_fs(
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
    assert!(validation_text.contains(super::super::crown::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::super::crown::MANTLE_PRODUCER_PROFILE), "{validation_text}");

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
