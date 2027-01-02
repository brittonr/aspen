//! Positive and negative daemon tests for canonical `kamacite-preserves-packed-canonical-v2`
//! `source-gate-trust` admission through `noble-admit-core` + `&PinnedTrustRootSet`.
// r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
// r[verify molten.preserves.kamacite_envelope_canonical_v2]

mod cases;
mod pkgbuild;
mod switch;

use super::super::types::MantleFs;

const TEST_NIX_BIN_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-v2-0.1.0/bin/molten";
const TEST_NIX_CA_DIR: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-noble-fleet-tcb-v2-0.1.0";
const TEST_BUNDLES: [&str; 2] = ["noble-core-v2.npkg", "noble-crypto-v2.npkg"];

struct MappedV2Fs {
    dirs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    bins: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
}

impl MantleFs for MappedV2Fs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        let actual = self.dirs.get(path).ok_or_else(|| super::super::super::invalid("unmapped test CA dir"))?;
        cap_std::fs::Dir::open_ambient_dir(actual, cap_std::ambient_authority()).map_err(crate::failures::Failure::from)
    }

    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
        let actual = self.bins.get(path).ok_or_else(|| super::super::super::invalid("unmapped test binary"))?;
        let file = std::fs::File::open(actual).map_err(crate::failures::Failure::from)?;
        super::super::super::measure::hash_regular_file(file, super::super::super::measure::MAX_EXECUTABLE_BYTES)
    }
}

struct V2Fixture {
    _workspace: crate::test_support::ProcessWorkspace,
    root_path: std::path::PathBuf,
    bin_file: std::path::PathBuf,
    ca_dir: std::path::PathBuf,
    pins_file: std::path::PathBuf,
    legacy_signing_key: ed25519_dalek::SigningKey,
    store_bin_path: String,
    store_ca_dir: String,
}

impl V2Fixture {
    fn new(label: &str) -> Result<Self, String> {
        let workspace = crate::test_support::process_workspace(label).map_err(|e| format!("{e}"))?;
        let root_path = workspace.join("state-root");
        let ca_dir = workspace.join("fleet-tcb-ca");
        std::fs::create_dir_all(&root_path).map_err(|e| format!("{e}"))?;
        std::fs::create_dir_all(&ca_dir).map_err(|e| format!("{e}"))?;

        let bin_file = workspace.join("molten-v2-bin");
        std::fs::write(&bin_file, b"\x7fELF\x02\x01\x01\x00mantle-v2-preserves-test-bin")
            .map_err(|e| format!("{e}"))?;

        let valid_lms = blake3::hash(b"operator-production-lms-root-key-v2").to_hex().to_string();
        let mut bundles_json = Vec::with_capacity(TEST_BUNDLES.len());
        for name in TEST_BUNDLES {
            let npkg_bytes = pkgbuild::build_valid_v2_npkg(name.as_bytes(), 2)?;
            let npkg_hash = blake3::hash(&npkg_bytes).to_hex().to_string();
            std::fs::write(ca_dir.join(name), &npkg_bytes).map_err(|e| format!("{e}"))?;
            bundles_json.push(serde_json::json!({
                "filename": name,
                "blake3": npkg_hash,
                "lms_pubkey_blake3": valid_lms,
            }));
        }

        let pins_file = ca_dir.join(super::super::types::FLEET_TCB_PINS_FILE);
        let pins = serde_json::json!({
            "schema": super::super::types::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": valid_lms,
            "bundles": bundles_json,
        });
        let pins_bytes = serde_json::to_vec_pretty(&pins).map_err(|e| format!("{e}"))?;
        std::fs::write(&pins_file, &pins_bytes).map_err(|e| format!("{e}"))?;
        debug_assert_eq!(bundles_json.len(), TEST_BUNDLES.len());
        debug_assert!(pins_file.is_file());

        Ok(Self {
            _workspace: workspace,
            root_path,
            bin_file,
            ca_dir,
            pins_file,
            legacy_signing_key: ed25519_dalek::SigningKey::from_bytes(&[0x42; 32]),
            store_bin_path: String::from(TEST_NIX_BIN_PATH),
            store_ca_dir: String::from(TEST_NIX_CA_DIR),
        })
    }

    fn fs(&self) -> MappedV2Fs {
        MappedV2Fs {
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

    fn legacy_trusted_pubkeys(&self) -> Vec<String> {
        vec![hex::encode(self.legacy_signing_key.verifying_key().to_bytes())]
    }
}

fn compiled_operator_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[0x51; 32])
}

fn compiled_operator_anchors() -> &'static [molten_authority_shell::noble_admit::CompiledTrustAnchor] {
    static PUBKEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    static ANCHORS: std::sync::OnceLock<[molten_authority_shell::noble_admit::CompiledTrustAnchor; 1]> =
        std::sync::OnceLock::new();
    ANCHORS.get_or_init(|| {
        let pk = PUBKEY.get_or_init(|| compiled_operator_key().verifying_key().to_bytes());
        [molten_authority_shell::noble_admit::CompiledTrustAnchor {
            label: "daemon-test-compiled-tcb-root",
            ed25519_public_key: pk,
        }]
    })
}

fn seal_v2_for_fixture(
    fixture: &V2Fixture,
    bin_path: &str,
    bin_hash: blake3::Hash,
    signing_key: &ed25519_dalek::SigningKey,
) -> Result<Vec<u8>, String> {
    let pins_bytes = std::fs::read(&fixture.pins_file).map_err(|e| format!("{e}"))?;
    let pins_hash = blake3::hash(&pins_bytes);
    let bin_hex = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(bin_hash.to_hex().as_str())
        .map_err(|e| format!("{e}"))?;
    let pins_hex = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(pins_hash.to_hex().as_str())
        .map_err(|e| format!("{e}"))?;
    let envelope = molten_authority_shell::noble_admit::sign_and_seal_source_gate_trust_envelope(
        molten_authority_shell::noble_admit::SourceGateTrustSignInput {
            host: "aspen-daemon-v2",
            molten_bin_path: bin_path,
            molten_bin_blake3: bin_hex,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_blake3: pins_hex,
        },
        signing_key,
    )
    .map_err(|e| format!("{e}"))?;
    let canonical = envelope.to_canonical_bytes();
    debug_assert!(!bin_path.is_empty());
    debug_assert!(!canonical.is_empty());
    Ok(canonical)
}

#[test]
fn load_measured_discovers_v2_only_state_root_without_legacy_json() {
    let fixture = V2Fixture::new("daemon-v2-load-measured").expect("create fixture");
    let operator_key = compiled_operator_key();
    let attacker_key = ed25519_dalek::SigningKey::from_bytes(&[0x9d; 32]);
    let pinned_set =
        molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(compiled_operator_anchors())
            .expect("compiled operator root set");

    let bin_hash = blake3::hash(&std::fs::read(&fixture.bin_file).expect("read bin"));
    let valid_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &operator_key).expect("seal valid");
    std::fs::write(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE), &valid_wire)
        .expect("write v2 only");
    assert!(!fixture.root_path.join(super::super::types::SOURCE_GATE_TRUST_FILE).exists());
    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open root");

    let live_err = format!(
        "{:?}",
        super::super::super::admission::load_measured(&root, super::super::super::Measurement::SelectedOutput)
            .expect_err("empty COMPILED_TCB_TRUST_ANCHORS must fail closed")
    );
    assert!(live_err.contains("compiled TCB PinnedTrustRootSet unavailable"), "{live_err}");

    let accepted = super::super::super::admission::load_measured_with_v2_roots(
        &root,
        super::super::super::Measurement::SelectedOutput,
        Some(&pinned_set),
        &fixture.fs(),
    )
    .expect("load_measured_with_v2_roots must admit v2-only state root");
    assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&valid_wire));

    std::fs::remove_file(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE))
        .expect("remove primary v2");
    let proc_hash = super::super::super::measure::executing_hash().expect("executing hash");
    let proc_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, proc_hash, &operator_key).expect("seal proc");
    std::fs::write(fixture.root_path.join(super::generation_keyed_trust_v2_filename(proc_hash)), &proc_wire)
        .expect("write gen v2");
    super::super::super::admission::load_measured_with_v2_roots(
        &root,
        super::super::super::Measurement::CurrentProcess,
        Some(&pinned_set),
        &fixture.fs(),
    )
    .expect("load_measured_with_v2_roots must admit generation-keyed v2-only rollback root");

    let attacker_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &attacker_key).expect("seal attacker");
    std::fs::write(
        fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
        &attacker_wire,
    )
    .expect("write attacker v2");
    super::super::super::admission::load_measured_with_v2_roots(
        &root,
        super::super::super::Measurement::SelectedOutput,
        Some(&pinned_set),
        &fixture.fs(),
    )
    .expect_err("self-signed attacker v2 envelope must deny through load_measured_with_v2_roots");
}
