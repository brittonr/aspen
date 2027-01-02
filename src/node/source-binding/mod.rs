//! Capability-rooted normal-startup evidence. The trust file is operator authority, not evidence.
//!
//! A node admits the runtime output of `molten-nix-source-binding-v2` and measures only its
//! declared runtime closure. The build attestation is verified off-node by
//! [`verify_source_evidence`].
// r[impl molten.audit_f02.real_evidence]
// r[impl molten.startup_binding.refresh]

mod admission;
#[path = "approval/attestation.rs"]
mod attestation;
#[path = "exec/closure.rs"]
mod closure;
#[path = "exec/closure-cache.rs"]
mod closure_cache;
#[path = "mantle.rs"]
mod crown;
mod measure;
#[path = "exec/nixadmit.rs"]
mod nixadmit;
#[path = "exec/process.rs"]
mod process;
#[cfg(test)]
#[path = "tests/split-fixture.rs"]
mod split_fixture;
#[cfg(test)]
#[path = "tests/split-tests.rs"]
mod split_tests;
mod store;
#[cfg(test)]
#[path = "tests/mantle-tests.rs"]
mod tcbtests;
#[cfg(test)]
#[path = "tests/tests.rs"]
pub(super) mod tests;

mod crown_facade {
    mod trust_items {
        pub use super::super::attestation::VerificationEvidence;
        pub use super::super::attestation::VerificationInput;
        pub use super::super::attestation::verify_source_evidence;
        pub use super::super::crown::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE;
        pub use super::super::crown::DEV_CI_LMS_PUBKEY_BLAKE3_HEX;
        pub use super::super::crown::FLEET_TCB_MIN_DUAL_ISA_KERNELS;
        pub use super::super::crown::FLEET_TCB_PINS_FILE;
        pub use super::super::crown::FLEET_TCB_PINS_SCHEMA;
        pub use super::super::crown::FleetTcbBundlePin;
        pub use super::super::crown::FleetTcbPinsManifest;
        pub use super::super::crown::MANTLE_PRODUCER_PROFILE;
        pub use super::super::crown::MANTLE_TRUST_SCHEMA;
    }

    mod format_items {
        pub use super::super::crown::MantleAdmissionNonClaims;
        pub use super::super::crown::MantleTrust;
        pub use super::super::crown::NFAT_HEADER_SIZE;
        pub use super::super::crown::NFAT_MAX_SLICES;
        pub use super::super::crown::NFAT_RECORD_SIZE;
        pub use super::super::crown::NFAT_V1_MAGIC;
        pub use super::super::crown::NLD1_DIGEST_DOMAIN;
        pub use super::super::crown::NLD1_HEADER_PREFIX_BYTES;
        pub use super::super::crown::NLD1_HEADER_SIZE;
        pub use super::super::crown::NLD1_MAGIC;
        pub use super::super::crown::NLD1_MIN_LEN;
        pub use super::super::crown::NLD1_VERSION_V1;
    }

    mod npkg_flags {
        pub use super::super::crown::NPKG_FLAG_ELF_DYN;
        pub use super::super::crown::NPKG_FLAG_ELF_EXEC;
        pub use super::super::crown::NPKG_FLAG_FAT_MULTI_ISA;
        pub use super::super::crown::NPKG_FLAG_HAS_APPROVAL;
        pub use super::super::crown::NPKG_FLAG_HAS_EXEC_TEXT;
        pub use super::super::crown::NPKG_FLAG_HAS_PROOF_TABLE;
        pub use super::super::crown::NPKG_FLAG_HAS_WITNESS;
        pub use super::super::crown::NPKG_MAX_SYMBOLS;
        pub use super::super::crown::NPKG_PAGE_SIZE;
        pub use super::super::crown::NPKG_SYM_ISA_MAX;
        pub use super::super::crown::NPKG_SYM_NAME_MAX;
        pub use super::super::crown::NPKG_SYMTAB_ENTRY_SIZE;
    }

    mod npkg_proofs {
        pub use super::super::crown::NPKG_V3_EXT_HDR_DOMAIN;
        pub use super::super::crown::NPKG_V3_HEADER_SIZE;
        pub use super::super::crown::NPKG_V3_MAGIC;
        pub use super::super::crown::NPKG_V3_VERIFICATION_DEPTH;
        pub use super::super::crown::NPKG_VERSION_V3;
        pub use super::super::crown::NPTB_ENTRY_SIZE;
        pub use super::super::crown::NPTB_HEADER_SIZE;
        pub use super::super::crown::NPTB_MAX_ENTRIES;
        pub use super::super::crown::NPTB_V1_MAGIC;
        pub use super::super::crown::NpkgV3Verification;
        pub use super::super::crown::SOURCE_GATE_TRUST_FILE;
        pub use super::super::crown::TRUSTED_SOURCE_GATE_PUBKEYS_ENV;
    }

    mod signer_ops {
        pub use super::super::crown::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA;
        pub use super::super::crown::TrustDigestInputs;
        pub use super::super::crown::TrustedSourceGatePubkeysFile;
        pub use super::super::crown::canonical_signing_message;
        pub use super::super::crown::generate_ed25519_seed;
        pub use super::super::crown::generate_ed25519_seed_with;
        pub use super::super::crown::generation_keyed_trust_filename;
        pub use super::super::crown::install_captured_trusted_pubkeys_env;
        pub use super::super::crown::load_operator_trusted_ed25519_public_keys;
        pub use super::super::crown::load_operator_trusted_ed25519_public_keys_from_env_value;
        pub use super::super::crown::load_trusted_ed25519_public_keys_from_file;
        pub use super::super::crown::parse_ed25519_seed;
    }

    mod verify_ops {
        pub use super::super::crown::SigningMessageInput;
        pub use super::super::crown::parse_trusted_ed25519_public_keys_env;
        pub use super::super::crown::parse_trusted_ed25519_public_keys_json;
        pub use super::super::crown::random_staging_nonce;
        pub use super::super::crown::random_staging_nonce_with;
        pub use super::super::crown::seal_mantle_trust_from_digests;
        pub use super::super::crown::seal_mantle_trust_paths;
        pub use super::super::crown::validate_fleet_tcb_pins_bytes;
        pub use super::super::crown::validate_npkg_v3_bytes;
    }

    pub use self::format_items::*;
    pub use self::npkg_flags::*;
    pub use self::npkg_proofs::*;
    pub use self::signer_ops::*;
    pub use self::trust_items::*;
    pub use self::verify_ops::*;
}

pub(super) use nixadmit::*;

pub use self::crown_facade::*;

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
#[octet::sealed_enum]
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

fn invalid(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}
