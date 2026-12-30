//! Capability-rooted normal-startup evidence. The trust file is operator authority, not evidence.
//!
//! A node admits the runtime output of `molten-nix-source-binding-v2` and measures only its
//! declared runtime closure. The build attestation is verified off-node by
//! [`verify_source_attestation`].
// r[impl molten.audit_f02.real_evidence]
// r[impl molten.startup_binding.refresh]

mod admission;
#[path = "approval/attestation.rs"]
mod attestation;
mod closure;
#[path = "closure-cache.rs"]
mod closure_cache;
mod mantle;
#[cfg(test)]
#[path = "tests/mantle-tests.rs"]
mod mantle_tests;
mod measure;
mod process;
#[cfg(test)]
#[path = "tests/split-fixture.rs"]
mod split_fixture;
#[cfg(test)]
#[path = "tests/split-tests.rs"]
mod split_tests;
mod store;
#[cfg(test)]
#[path = "tests/tests.rs"]
pub(super) mod tests;

pub use attestation::AttestationInput;
pub use attestation::AttestationVerification;
pub use attestation::verify_source_attestation;
pub use mantle::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE;
pub use mantle::DEV_CI_LMS_PUBKEY_BLAKE3_HEX;
pub use mantle::FLEET_TCB_MIN_DUAL_ISA_KERNELS;
pub use mantle::FLEET_TCB_PINS_FILE;
pub use mantle::FLEET_TCB_PINS_SCHEMA;
pub use mantle::FleetTcbBundlePin;
pub use mantle::FleetTcbPinsManifest;
pub use mantle::MANTLE_PRODUCER_PROFILE;
pub use mantle::MANTLE_TRUST_SCHEMA;
pub use mantle::MantleAdmissionNonClaims;
pub use mantle::MantleTrust;
pub use mantle::NFAT_HEADER_SIZE;
pub use mantle::NFAT_MAX_SLICES;
pub use mantle::NFAT_RECORD_SIZE;
pub use mantle::NFAT_V1_MAGIC;
pub use mantle::NLD1_DIGEST_DOMAIN;
pub use mantle::NLD1_HEADER_PREFIX_BYTES;
pub use mantle::NLD1_HEADER_SIZE;
pub use mantle::NLD1_MAGIC;
pub use mantle::NLD1_MIN_LEN;
pub use mantle::NLD1_VERSION_V1;
pub use mantle::NPKG_FLAG_ELF_DYN;
pub use mantle::NPKG_FLAG_ELF_EXEC;
pub use mantle::NPKG_FLAG_FAT_MULTI_ISA;
pub use mantle::NPKG_FLAG_HAS_APPROVAL;
pub use mantle::NPKG_FLAG_HAS_EXEC_TEXT;
pub use mantle::NPKG_FLAG_HAS_PROOF_TABLE;
pub use mantle::NPKG_FLAG_HAS_WITNESS;
pub use mantle::NPKG_MAX_SYMBOLS;
pub use mantle::NPKG_PAGE_SIZE;
pub use mantle::NPKG_SYM_ISA_MAX;
pub use mantle::NPKG_SYM_NAME_MAX;
pub use mantle::NPKG_SYMTAB_ENTRY_SIZE;
pub use mantle::NPKG_V3_EXT_HDR_DOMAIN;
pub use mantle::NPKG_V3_HEADER_SIZE;
pub use mantle::NPKG_V3_MAGIC;
pub use mantle::NPKG_V3_VERIFICATION_DEPTH;
pub use mantle::NPKG_VERSION_V3;
pub use mantle::NPTB_ENTRY_SIZE;
pub use mantle::NPTB_HEADER_SIZE;
pub use mantle::NPTB_MAX_ENTRIES;
pub use mantle::NPTB_V1_MAGIC;
pub use mantle::NpkgV3Verification;
pub use mantle::SOURCE_GATE_TRUST_FILE;
pub use mantle::TRUSTED_SOURCE_GATE_PUBKEYS_ENV;
pub use mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA;
pub use mantle::TrustDigestInputs;
pub use mantle::TrustedSourceGatePubkeysFile;
pub use mantle::canonical_signing_message;
pub use mantle::generate_ed25519_seed;
pub use mantle::generate_ed25519_seed_with;
pub use mantle::generation_keyed_trust_filename;
pub use mantle::install_captured_trusted_pubkeys_env;
pub use mantle::load_operator_trusted_ed25519_public_keys;
pub use mantle::load_operator_trusted_ed25519_public_keys_from_env_value;
pub use mantle::load_trusted_ed25519_public_keys_from_file;
pub use mantle::parse_ed25519_seed;
pub use mantle::parse_trusted_ed25519_public_keys_env;
pub use mantle::parse_trusted_ed25519_public_keys_json;
pub use mantle::random_staging_nonce;
pub use mantle::random_staging_nonce_with;
pub use mantle::seal_mantle_trust_from_digests;
pub use mantle::seal_mantle_trust_paths;
pub use mantle::validate_fleet_tcb_pins_bytes;
pub use mantle::validate_npkg_v3_bytes;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum StoreMode {
    /// Use `--store daemon` when the Nix daemon socket exists; otherwise fall back to
    /// `--store local?read-only=true` with `read-only-local-store` for read-only verification.
    #[default]
    Auto,
    /// Strictly require the Nix daemon (`--store daemon`).
    Daemon,
    /// Strictly use the daemon-free read-only local store (`--store local?read-only=true`).
    ReadOnlyLocal,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Trust {
    schema: String,
    nix: std::path::PathBuf,
    output: std::path::PathBuf,
    public_key: String,
    selection: molten_core::startup_binding::Selection,
    #[serde(default)]
    store_mode: StoreMode,
}

impl Trust {
    fn verifier(&self) -> process::Verifier<'_> {
        process::Verifier {
            nix: &self.nix,
            public_key: &self.public_key,
            store_mode: self.store_mode,
            daemon_socket: std::path::Path::new(process::DEFAULT_DAEMON_SOCKET),
        }
    }
}

/// Evidence from actual source admission, not an activation or authority credential.
pub struct GateValidation {
    pub binding_ref: String,
    pub validation_ref: String,
    pub validation_value: preserves::IOValue,
}

pub fn gate_validation_with_root(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<GateValidation> {
    let source = load(root)?;
    Ok(GateValidation {
        binding_ref: source.binding_ref,
        validation_ref: source.validation_ref,
        validation_value: source.validation_value,
    })
}

/// Strict Octet gate content from the authenticated source binding of the executing candidate.
///
/// Constructed only by source-binding admission (or its `cfg(test)` fixture), so a caller cannot
/// pass a fabricated or caller-supplied gate receipt where authenticated source evidence is
/// required.
// r[impl molten.upgrades.authenticated_source_gate]
#[derive(Debug, Clone)]
pub struct AuthenticatedGate {
    binding_ref: String,
    gate_ref: String,
    gate_value: preserves::IOValue,
    validation_ref: String,
}

impl AuthenticatedGate {
    pub fn binding_ref(&self) -> &str {
        &self.binding_ref
    }

    pub fn gate_ref(&self) -> &str {
        &self.gate_ref
    }

    pub fn gate_value(&self) -> &preserves::IOValue {
        &self.gate_value
    }

    /// Ref of the `node-source-binding-validation-v2` record that admitted the binding.
    pub fn validation_ref(&self) -> &str {
        &self.validation_ref
    }

    fn from_accepted(source: Accepted) -> Self {
        Self {
            binding_ref: source.binding_ref,
            gate_ref: source.gate_ref,
            gate_value: source.gate_value,
            validation_ref: source.validation_ref,
        }
    }

    /// Test-only authenticated gate over the synthetic fixture receipt; no producer is
    /// authenticated.
    #[cfg(test)]
    pub(crate) fn fixture() -> crate::failures::Result<Self> {
        tests::fixture().map(Self::from_accepted)
    }

    /// Test-only: replace the admitted gate content to exercise downstream re-validation.
    #[cfg(test)]
    pub(crate) fn with_gate_value_for_tests(mut self, gate_value: preserves::IOValue) -> crate::failures::Result<Self> {
        self.gate_ref = crate::codec::canonical_hash(&gate_value)?;
        self.gate_value = gate_value;
        Ok(self)
    }
}

/// Loads `source-gate-trust.json` from `root` and runs the same authenticated admission as node
/// startup: producer output authentication, executing-binary measurement and produced-gate
/// validation.
pub fn authenticated_gate_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<AuthenticatedGate> {
    load(root).map(AuthenticatedGate::from_accepted)
}

/// Authoring-only verification. This cannot construct a current-process startup token.
pub struct SelectedNodeOutputValidation {
    pub binding_ref: String,
    pub expected_startup_validation_ref: String,
    pub selected_output_validation_ref: String,
    pub selected_output_validation_value: preserves::IOValue,
}

pub fn verify_selected_node_output_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<SelectedNodeOutputValidation> {
    let selected = admission::load_measured(root, Measurement::SelectedOutput)?;
    let value = crate::codec::record("node-selected-source-binding-validation-v1", vec![
        crate::codec::string("selected-output-only-no-current-process-admission"),
        crate::codec::string(&selected.binding_ref),
        crate::codec::string(&selected.validation_ref),
        crate::codec::string(&selected.gate_ref),
    ]);
    Ok(SelectedNodeOutputValidation {
        binding_ref: selected.binding_ref,
        expected_startup_validation_ref: selected.validation_ref,
        selected_output_validation_ref: crate::codec::canonical_hash(&value)?,
        selected_output_validation_value: value,
    })
}

#[derive(Clone, Copy)]
enum Measurement {
    CurrentProcess,
    SelectedOutput,
}

#[derive(Debug)]
pub(super) struct Accepted {
    pub(super) binding_ref: String,
    pub(super) gate_ref: String,
    pub(super) gate_value: preserves::IOValue,
    pub(super) validation_ref: String,
    pub(super) validation_value: preserves::IOValue,
}

/// Composes a pure runtime start only after the same authenticated source gate as the daemon.
pub fn start_runtime_with_root(
    root: &crate::node_state::DirectoryRoot,
    mut input: crate::kernel::NodeRuntimeStartInput,
) -> crate::failures::Result<crate::kernel::NodeRuntimeStart> {
    let source = load(root)?;
    let gate = crate::kernel::ValidatedNodeSourceGate {
        binding_ref: source.binding_ref.clone(),
        gate_ref: source.gate_ref.clone(),
        validation_ref: source.validation_ref,
    };
    input.source_gate_receipt_refs = vec![source.gate_ref];
    input.source_gate_receipt_values = vec![source.gate_value];
    input.version_refs = vec![source.binding_ref];
    crate::kernel::start_node_runtime_with_source_gate(&input, &gate)
}

pub(super) fn load(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Accepted> {
    admission::load_measured(root, Measurement::CurrentProcess)
}

/// Only one exact immutable store output can carry a binding or an attestation.
fn validate_output_path(output: &std::path::Path) -> crate::failures::Result<()> {
    let is_valid = output.to_str().is_some_and(molten_core::store_path::is_canonical_store_root_entry);
    if !is_valid {
        return Err(invalid("source binding must name one exact immutable store output (/mantle/store or /nix/store)"));
    }
    Ok(())
}

/// One independently selected full public key, never a list or a bare key name.
fn validate_public_key(public_key: &str) -> crate::failures::Result<()> {
    if public_key.split_whitespace().count() != 1 || !public_key.contains(':') {
        return Err(invalid("source trust requires one independently selected full public key"));
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}
