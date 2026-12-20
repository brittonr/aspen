//! Positive and fail-closed negative tests for `molten-node-source-trust-v2-mantle`.

const NIX_BIN_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-0.1.0/bin/molten";
const NIX_CA_DIR: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-noble-fleet-tcb-0.1.0";
const MANTLE_BIN_PATH: &str = "/mantle/store/cccccccccccccccccccccccccccccccc-molten-0.1.0/bin/molten";
const MANTLE_CA_DIR: &str = "/mantle/store/dddddddddddddddddddddddddddddddd-noble-fleet-tcb-0.1.0";

struct MappedMantleFs {
    dirs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    bins: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
}

impl super::mantle::MantleFs for MappedMantleFs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        let actual = self.dirs.get(path).ok_or_else(|| super::invalid("unmapped test CA dir"))?;
        cap_std::fs::Dir::open_ambient_dir(actual, cap_std::ambient_authority()).map_err(crate::failures::Failure::from)
    }

    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
        let actual = self.bins.get(path).ok_or_else(|| super::invalid("unmapped test binary"))?;
        let file = std::fs::File::open(actual).map_err(crate::failures::Failure::from)?;
        super::measure::hash_regular_file(file, super::measure::MAX_EXECUTABLE_BYTES)
    }
}

struct MantleFixture {
    _workspace: crate::test_support::ProcessWorkspace,
    root_path: std::path::PathBuf,
    bin_file: std::path::PathBuf,
    ca_dir: std::path::PathBuf,
    pins_file: std::path::PathBuf,
    signing_key: ed25519_dalek::SigningKey,
    store_bin_path: String,
    store_ca_dir: String,
}

impl MantleFixture {
    fn new(label: &str, store_bin_path: &str, store_ca_dir: &str) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("isolated mantle workspace");
        let root_path = workspace.join("state-root");
        let ca_dir = workspace.join("fleet-tcb-ca");
        std::fs::create_dir_all(&root_path).expect("create state root");
        std::fs::create_dir_all(&ca_dir).expect("create ca dir");

        let bin_file = workspace.join("molten-test-bin");
        std::fs::write(&bin_file, b"\x7fELF\x02\x01\x01\x00mantle-zero-nix-test-binary").expect("write test binary");

        let pins_file = ca_dir.join(super::mantle::FLEET_TCB_PINS_FILE);
        let pins = serde_json::json!({
            "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "note": "fixture-a",
        });
        std::fs::write(&pins_file, serde_json::to_vec_pretty(&pins).expect("serialize pins")).expect("write pins");

        let signing_key = ed25519_dalek::SigningKey::from_bytes(&[0x42; 32]);
        Self {
            _workspace: workspace,
            root_path,
            bin_file,
            ca_dir,
            pins_file,
            signing_key,
            store_bin_path: store_bin_path.to_owned(),
            store_ca_dir: store_ca_dir.to_owned(),
        }
    }

    fn fs(&self) -> MappedMantleFs {
        MappedMantleFs {
            dirs: std::collections::BTreeMap::from([(
                std::path::PathBuf::from(&self.store_ca_dir),
                self.ca_dir.clone(),
            )]),
            bins: std::collections::BTreeMap::from([(
                std::path::PathBuf::from(&self.store_bin_path),
                self.bin_file.clone(),
            )]),
        }
    }

    fn seal_for_selected(&self) -> super::mantle::MantleTrust {
        let bin_hash = blake3::hash(&std::fs::read(&self.bin_file).expect("read test bin"));
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::mantle::seal_mantle_trust_from_digests(
            "britton-mac-pro",
            &self.store_bin_path,
            bin_hash,
            &self.store_ca_dir,
            pins_hash,
            &self.signing_key,
        )
        .expect("seal mantle trust")
    }

    fn seal_for_current_process(&self) -> super::mantle::MantleTrust {
        let bin_hash = super::measure::executing_hash().expect("hash /proc/self/exe");
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::mantle::seal_mantle_trust_from_digests(
            "aspen2",
            &self.store_bin_path,
            bin_hash,
            &self.store_ca_dir,
            pins_hash,
            &self.signing_key,
        )
        .expect("seal mantle trust for current process")
    }
}

fn flip_first_bit_hex(hex_str: &str) -> String {
    let mut bytes = hex::decode(hex_str).expect("valid hex");
    bytes[0] ^= 0x01;
    hex::encode(bytes)
}

#[test]
fn mantle_v2_admits_selected_output_and_current_process_with_zero_nix() {
    for (label, bin_path, ca_dir) in [
        ("mantle-v2-nix-store", NIX_BIN_PATH, NIX_CA_DIR),
        ("mantle-v2-mantle-store", MANTLE_BIN_PATH, MANTLE_CA_DIR),
    ] {
        let fixture = MantleFixture::new(label, bin_path, ca_dir);
        let trust = fixture.seal_for_selected();
        let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize trust");
        let accepted =
            super::mantle::admit_measured_with_fs(&trust_bytes, super::Measurement::SelectedOutput, &fixture.fs())
                .expect("v2-mantle selected-output admission succeeds with zero nix");

        assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&trust_bytes));
        assert_eq!(accepted.gate_ref, crate::codec::canonical_hash(&accepted.gate_value).expect("gate hash"));
        assert_eq!(
            accepted.validation_ref,
            crate::codec::canonical_hash(&accepted.validation_value).expect("validation hash")
        );
        let validation_text = format!("{:?}", accepted.validation_value);
        assert!(validation_text.contains("node-source-binding-validation-v2"), "{validation_text}");
        assert!(validation_text.contains(super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
        assert!(validation_text.contains(super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");
    }

    // CurrentProcess measurement hashes `/proc/self/exe` directly.
    let fixture = MantleFixture::new("mantle-v2-current-proc", NIX_BIN_PATH, NIX_CA_DIR);
    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize current-process trust");
    let accepted =
        super::mantle::admit_measured_with_fs(&trust_bytes, super::Measurement::CurrentProcess, &fixture.fs())
            .expect("v2-mantle current-process admission succeeds with zero nix");
    let validation_text = format!("{:?}", accepted.validation_value);
    assert!(validation_text.contains(super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");
}

#[test]
fn mantle_v2_passes_node_init_run_and_live_serve_startup_with_zero_nix() {
    let fixture = MantleFixture::new("mantle-v2-node-serve", NIX_BIN_PATH, NIX_CA_DIR);
    super::super::init_local(&super::super::InitInput {
        state_root: &fixture.root_path,
        node_id: "node:mantle-zero-nix",
    })
    .expect("node init succeeds");

    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize trust");
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &trust_bytes).expect("write trust file");

    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open state root");
    let accepted =
        super::mantle::admit_measured_with_fs(&trust_bytes, super::Measurement::CurrentProcess, &fixture.fs())
            .expect("v2-mantle admission succeeds");
    let run = super::super::running::run_local_with_accepted_for_tests(&root, accepted)
        .expect("node startup with v2-mantle accepted source succeeds");
    assert!(run.startup_ref.starts_with("blake3:"));

    let validation_text = std::fs::read_to_string(fixture.root_path.join("source-binding-validation.preserves"))
        .expect("source-binding-validation.preserves written");
    assert!(validation_text.contains(super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    runtime.block_on(async {
        let bound = super::super::bind_control_live_listener(&super::super::ControlLiveServeInput {
            state_root: &fixture.root_path,
            topic: super::super::DEFAULT_CONTROL_INGRESS_TOPIC,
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

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_signature_hex() {
    let fixture = MantleFixture::new("mantle-v2-bad-sig", NIX_BIN_PATH, NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    trust.signature_hex = flip_first_bit_hex(&trust.signature_hex);
    let bytes = serde_json::to_vec(&trust).expect("serialize tampered trust");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &fixture.fs())
            .expect_err("1-bit signature tamper must fail closed")
    );
    assert!(err.contains("signature"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_fleet_tcb_pins_on_disk() {
    let fixture = MantleFixture::new("mantle-v2-tampered-pins", NIX_BIN_PATH, NIX_CA_DIR);
    let trust = fixture.seal_for_selected();
    let bytes = serde_json::to_vec(&trust).expect("serialize trust");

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
        super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &fixture.fs())
            .expect_err("1-bit tamper in fleet-tcb-pins.json on disk must fail closed")
    );
    assert!(err.contains("fleet-tcb-pins.json BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_molten_bin_blake3_and_binary_mismatch() {
    let fixture = MantleFixture::new("mantle-v2-tampered-bin", NIX_BIN_PATH, NIX_CA_DIR);

    // Case 1: 1-bit tamper in molten_bin_blake3 in JSON without re-signing.
    let mut tampered_json = fixture.seal_for_selected();
    tampered_json.molten_bin_blake3 = flip_first_bit_hex(&tampered_json.molten_bin_blake3);
    let bytes = serde_json::to_vec(&tampered_json).expect("serialize");
    super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &fixture.fs())
        .expect_err("tampered molten_bin_blake3 in JSON must fail closed");

    // Case 2: validly signed trust, then 1-bit tamper in binary bytes on disk.
    let valid_trust = fixture.seal_for_selected();
    let valid_bytes = serde_json::to_vec(&valid_trust).expect("serialize");
    let mut bin_bytes = std::fs::read(&fixture.bin_file).expect("read binary");
    bin_bytes[0] ^= 0x01;
    std::fs::write(&fixture.bin_file, &bin_bytes).expect("write tampered binary");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&valid_bytes, super::Measurement::SelectedOutput, &fixture.fs())
            .expect_err("1-bit tamper in selected binary on disk must fail closed")
    );
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");

    // Case 3: CurrentProcess mismatch against fixture binary hash.
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&valid_bytes, super::Measurement::CurrentProcess, &fixture.fs())
            .expect_err("executing process mismatch must fail closed")
    );
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_unknown_field_in_trust_json() {
    let fixture = MantleFixture::new("mantle-v2-unknown-field", NIX_BIN_PATH, NIX_CA_DIR);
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
        super::admission::load_measured(&root, super::Measurement::SelectedOutput)
            .expect_err("unknown field must fail closed")
    );
    assert!(err.contains("unknown field"), "{err}");
}

#[test]
fn mantle_v2_rejects_wrong_ed25519_public_key() {
    let fixture = MantleFixture::new("mantle-v2-wrong-pubkey", NIX_BIN_PATH, NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    let other_key = ed25519_dalek::SigningKey::from_bytes(&[0x99; 32]);
    trust.ed25519_public_key = hex::encode(other_key.verifying_key().to_bytes());
    let bytes = serde_json::to_vec(&trust).expect("serialize");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &fixture.fs())
            .expect_err("wrong ed25519_public_key must fail closed")
    );
    assert!(err.contains("signature"), "{err}");
}

#[test]
fn mantle_v2_rejects_path_traversal_and_non_store_paths() {
    let fixture = MantleFixture::new("mantle-v2-traversal", NIX_BIN_PATH, NIX_CA_DIR);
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
        super::admission::load_measured(&root, super::Measurement::SelectedOutput)
            .expect_err(&format!("bad fleet_tcb_ca_dir {bad_ca} must fail closed"));
    }

    for bad_bin in ["/nix/store/aaaa-molten/../bin/molten", "/usr/bin/molten", "/tmp/molten"] {
        let mut trust = base.clone();
        trust.molten_bin_path = bad_bin.to_owned();
        let bytes = serde_json::to_vec(&trust).expect("serialize");
        super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &fixture.fs())
            .expect_err(&format!("bad molten_bin_path {bad_bin} must fail closed"));
    }
}

#[test]
fn mantle_v2_rejects_invalid_pins_manifest_symlink_and_oversized_pins() {
    // Low kernel count (< 32) rejected even when signed cleanly.
    let low_kernels = MantleFixture::new("mantle-v2-low-kernels", NIX_BIN_PATH, NIX_CA_DIR);
    let bad_pins = serde_json::json!({
        "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 31,
    });
    std::fs::write(&low_kernels.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&low_kernels.seal_for_selected()).expect("serialize");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&trust_bytes, super::Measurement::SelectedOutput, &low_kernels.fs())
            .expect_err("total_dual_isa_kernels < 32 must fail closed")
    );
    assert!(err.contains("below minimum"), "{err}");

    // Wrong schema rejected even when signed cleanly.
    let bad_schema = MantleFixture::new("mantle-v2-bad-pins-schema", NIX_BIN_PATH, NIX_CA_DIR);
    let wrong_pins = serde_json::json!({
        "schema": "noble-fleet-tcb-wrong/v0",
        "total_dual_isa_kernels": 64,
    });
    std::fs::write(&bad_schema.pins_file, serde_json::to_vec(&wrong_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&bad_schema.seal_for_selected()).expect("serialize");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&trust_bytes, super::Measurement::SelectedOutput, &bad_schema.fs())
            .expect_err("wrong fleet-tcb-pins.json schema must fail closed")
    );
    assert!(err.contains("unsupported fleet-tcb-pins.json schema"), "{err}");

    // Symlink fleet-tcb-pins.json rejected (O_NOFOLLOW).
    let symlink_fixture = MantleFixture::new("mantle-v2-symlink-pins", NIX_BIN_PATH, NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize");
    let target = symlink_fixture.ca_dir.join("real-pins.json");
    std::fs::rename(&symlink_fixture.pins_file, &target).expect("move pins");
    std::os::unix::fs::symlink(&target, &symlink_fixture.pins_file).expect("symlink pins");
    super::mantle::admit_measured_with_fs(&trust_bytes, super::Measurement::SelectedOutput, &symlink_fixture.fs())
        .expect_err("symlinked fleet-tcb-pins.json must fail closed");

    // Oversized fleet-tcb-pins.json (> 1 MiB) rejected.
    let oversized_fixture = MantleFixture::new("mantle-v2-oversized-pins", NIX_BIN_PATH, NIX_CA_DIR);
    let oversized_pad = "x".repeat(1_048_576);
    let oversized_json = format!(
        r#"{{"schema":"{}","total_dual_isa_kernels":36,"pad":"{oversized_pad}"}}"#,
        super::mantle::FLEET_TCB_PINS_SCHEMA
    );
    std::fs::write(&oversized_fixture.pins_file, oversized_json.as_bytes()).expect("write oversized pins");
    let oversized_trust = serde_json::to_vec(&oversized_fixture.seal_for_selected()).expect("serialize");
    super::mantle::admit_measured_with_fs(
        &oversized_trust,
        super::Measurement::SelectedOutput,
        &oversized_fixture.fs(),
    )
    .expect_err("oversized fleet-tcb-pins.json (> 1 MiB) must fail closed");

    let upper_fixture = MantleFixture::new("mantle-v2-upper-hex", NIX_BIN_PATH, NIX_CA_DIR);

    // Empty host and NUL-byte host rejected.
    for bad_host in ["", "britton\0mac"] {
        let mut bad_host_trust = upper_fixture.seal_for_selected();
        bad_host_trust.host = bad_host.to_owned();
        let bad_host_bytes = serde_json::to_vec(&bad_host_trust).expect("serialize");
        super::mantle::admit_measured_with_fs(&bad_host_bytes, super::Measurement::SelectedOutput, &upper_fixture.fs())
            .expect_err("empty or NUL host must fail closed");
    }

    // Uppercase hex rejected.
    let mut upper_trust = upper_fixture.seal_for_selected();
    upper_trust.molten_bin_blake3 = upper_trust.molten_bin_blake3.to_ascii_uppercase();
    let upper_bytes = serde_json::to_vec(&upper_trust).expect("serialize");
    super::mantle::admit_measured_with_fs(&upper_bytes, super::Measurement::SelectedOutput, &upper_fixture.fs())
        .expect_err("uppercase hex must fail closed");
}
