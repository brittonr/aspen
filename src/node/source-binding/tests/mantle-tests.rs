//! Positive and fail-closed negative tests for `molten-node-source-trust-v2-mantle`.

#[path = "mantle/envfiles.rs"]
mod envfiles;
#[path = "mantle/gating.rs"]
mod gating;
#[path = "mantle/mutcases.rs"]
mod mutcases;
#[path = "mantle/pincases.rs"]
mod pincases;
#[path = "mantle/pkgbuild.rs"]
mod pkgbuild;
#[path = "mantle/pkgcases.rs"]
mod pkgcases;

const NIX_BIN_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-0.1.0/bin/molten";
const NIX_CA_DIR: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-noble-fleet-tcb-0.1.0";
const MANTLE_BIN_PATH: &str = "/mantle/store/cccccccccccccccccccccccccccccccc-molten-0.1.0/bin/molten";
const MANTLE_CA_DIR: &str = "/mantle/store/dddddddddddddddddddddddddddddddd-noble-fleet-tcb-0.1.0";

const FIXTURE_BUNDLES: [&str; 2] = ["noble-core-x86_64-aarch64.npkg", "noble-crypto-x86_64-aarch64.npkg"];

struct MappedMantleFs {
    dirs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    bins: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
}

impl super::crown::MantleFs for MappedMantleFs {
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

struct StorePaths<'a> {
    store_bin_path: &'a str,
    store_ca_dir: &'a str,
}

impl MantleFixture {
    fn new(label: &str) -> Self {
        Self::with_paths(label, StorePaths {
            store_bin_path: NIX_BIN_PATH,
            store_ca_dir: NIX_CA_DIR,
        })
    }

    fn with_paths(label: &str, paths: StorePaths<'_>) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("isolated mantle workspace");
        let root_path = workspace.join("state-root");
        let ca_dir = workspace.join("fleet-tcb-ca");
        std::fs::create_dir_all(&root_path).expect("create state root");
        std::fs::create_dir_all(&ca_dir).expect("create ca dir");

        let bin_file = workspace.join("molten-test-bin");
        std::fs::write(&bin_file, b"\x7fELF\x02\x01\x01\x00mantle-zero-nix-test-binary").expect("write test binary");

        let valid_lms_pubkey_blake3 = blake3::hash(b"operator-production-lms-root-key-v1").to_hex().to_string();
        let mut bundles_json = Vec::with_capacity(FIXTURE_BUNDLES.len());
        for name in FIXTURE_BUNDLES {
            let npkg_bytes = pkgbuild::build_valid_npkg_v3(name.as_bytes(), 2);
            let npkg_hash = blake3::hash(&npkg_bytes).to_hex().to_string();
            std::fs::write(ca_dir.join(name), &npkg_bytes).expect("write fixture npkg");
            bundles_json.push(serde_json::json!({
                "filename": name,
                "blake3": npkg_hash,
                "lms_pubkey_blake3": valid_lms_pubkey_blake3,
            }));
        }

        let pins_file = ca_dir.join(super::crown::FLEET_TCB_PINS_FILE);
        let pins = serde_json::json!({
            "schema": super::crown::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": valid_lms_pubkey_blake3,
            "bundles": bundles_json,
            "note": "fixture-a",
        });
        std::fs::write(&pins_file, serde_json::to_vec_pretty(&pins).expect("serialize pins")).expect("write pins");

        let signing_key = ed25519_dalek::SigningKey::from_bytes(&[0x42; 32]);
        debug_assert_eq!(bundles_json.len(), FIXTURE_BUNDLES.len());
        debug_assert!(pins_file.is_file());
        Self {
            _workspace: workspace,
            root_path,
            bin_file,
            ca_dir,
            pins_file,
            signing_key,
            store_bin_path: paths.store_bin_path.to_owned(),
            store_ca_dir: paths.store_ca_dir.to_owned(),
        }
    }

    fn trusted_pubkeys(&self) -> Vec<String> {
        vec![hex::encode(self.signing_key.verifying_key().to_bytes())]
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

    fn seal_for_selected_with_key(&self, key: &ed25519_dalek::SigningKey) -> super::crown::MantleTrust {
        let bin_hash = blake3::hash(&std::fs::read(&self.bin_file).expect("read test bin"));
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::crown::seal_mantle_trust_from_digests(
            &super::crown::TrustDigestInputs {
                host: "britton-mac-pro",
                molten_bin_path: &self.store_bin_path,
                molten_bin_hash: bin_hash,
                fleet_tcb_ca_dir: &self.store_ca_dir,
                fleet_tcb_pins_hash: pins_hash,
            },
            key,
        )
        .expect("seal mantle trust")
    }

    fn seal_for_selected(&self) -> super::crown::MantleTrust {
        self.seal_for_selected_with_key(&self.signing_key)
    }

    fn seal_for_current_process(&self) -> super::crown::MantleTrust {
        let bin_hash = super::measure::executing_hash().expect("hash /proc/self/exe");
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::crown::seal_mantle_trust_from_digests(
            &super::crown::TrustDigestInputs {
                host: "aspen2",
                molten_bin_path: &self.store_bin_path,
                molten_bin_hash: bin_hash,
                fleet_tcb_ca_dir: &self.store_ca_dir,
                fleet_tcb_pins_hash: pins_hash,
            },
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
