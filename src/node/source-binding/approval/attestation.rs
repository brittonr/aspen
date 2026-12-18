//! Approval-host verification of a build attestation against its runtime binding.
//!
//! Nodes never run this: it NAR-measures the whole build closure, which only the build or approval
//! host holds. It authenticates both outputs by the selected key, requires `provenance_ref` to name
//! the attestation's `build-closure` bytes, measures every build path, and, when asked, rebuilds
//! the candidate derivation and requires bit-identical outputs.
// r[impl molten.startup_binding.attestation_verification]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "the approval-host API keeps the attestation names it is exported under from `node_daemon`"
    )
)]

use super::store::Store;

const MANIFEST_FILE: &str = "attestation.json";
const MANIFEST_MAX_BYTES: u64 = 65_536;
const DERIVATION_FILE: &str = "candidate.drv";
const DERIVATION_MAX_BYTES: u64 = 16_777_216;

/// Operator selection: the verifier, the signer's full public key and the two exact outputs.
pub struct AttestationInput {
    pub nix: std::path::PathBuf,
    pub public_key: String,
    pub runtime: std::path::PathBuf,
    pub attestation: std::path::PathBuf,
    pub rebuild: bool,
}

/// Approval evidence only: it grants no startup admission and no production authority.
pub struct AttestationVerification {
    pub binding_ref: String,
    pub provenance_ref: String,
    pub verification_ref: String,
    pub verification_value: preserves::IOValue,
}

pub fn verify_source_attestation(input: &AttestationInput) -> crate::failures::Result<AttestationVerification> {
    if !input.nix.is_absolute() {
        return Err(super::invalid("the attestation verifier needs an absolute Nix executable"));
    }
    super::validate_public_key(&input.public_key)?;
    let store = super::process::Verifier {
        nix: &input.nix,
        public_key: &input.public_key,
        store_mode: super::StoreMode::Auto,
        daemon_socket: std::path::Path::new(super::process::DEFAULT_DAEMON_SOCKET),
    };
    verify_with(&store, &input.runtime, &input.attestation, input.rebuild)
}

pub(super) fn verify_with(
    store: &dyn Store,
    runtime_path: &std::path::Path,
    attestation_path: &std::path::Path,
    rebuild: bool,
) -> crate::failures::Result<AttestationVerification> {
    let runtime = store.open(runtime_path)?;
    let attestation = store.open(attestation_path)?;
    let (binding, binding_ref, profile) = super::admission::read_retained(&runtime)?;
    let runtime_closure = store.authenticate(runtime_path)?;
    store.authenticate(attestation_path)?;
    let shipped = super::admission::runtime_closure(&runtime, runtime_path, profile, &runtime_closure)?;
    let build = super::closure::read(&attestation, &molten_core::startup_binding::closure::BUILD)?;
    let manifest = read_manifest(&attestation)?;
    let build_closure_ref = content_ref(
        &attestation,
        molten_core::startup_binding::closure::BUILD.file,
        molten_core::startup_binding::closure::MAX_CLOSURE_BYTES,
    )?;
    let derivation_ref = content_ref(&attestation, DERIVATION_FILE, DERIVATION_MAX_BYTES)?;
    let observed = molten_core::startup_binding::attestation::Observation {
        build_closure_ref: &build_closure_ref,
        derivation_ref: &derivation_ref,
    };
    molten_core::startup_binding::attestation::verify(&binding, &manifest, &shipped, &build, &observed)
        .map_err(|issue| super::invalid(format!("source attestation denied: {issue:?}")))?;
    require_executable(store, &runtime, &manifest)?;
    super::closure::measure(store, &shipped)?;
    super::closure::measure(store, &build)?;
    let rebuilt = if rebuild {
        store.rebuild(&manifest.derivation)?;
        "rebuilt-bit-identical"
    } else {
        "not-rebuilt"
    };
    let value = crate::codec::record("node-source-attestation-verification-v1", vec![
        crate::codec::string(&binding.producer_profile),
        crate::codec::string(&binding_ref),
        crate::codec::string(&binding.provenance_ref),
        crate::codec::string(&binding.executable_ref),
        crate::codec::string(&manifest.derivation_ref),
        crate::codec::string(rebuilt),
        crate::codec::string("approval-evidence-only-no-startup-or-production-authority"),
    ]);
    Ok(AttestationVerification {
        binding_ref,
        provenance_ref: binding.provenance_ref,
        verification_ref: crate::codec::canonical_hash(&value)?,
        verification_value: value,
    })
}

fn read_manifest(
    attestation: &cap_std::fs::Dir,
) -> crate::failures::Result<molten_core::startup_binding::attestation::Manifest> {
    let bytes = super::measure::read(attestation, MANIFEST_FILE, MANIFEST_MAX_BYTES)?;
    serde_json::from_slice(&bytes).map_err(|error| super::invalid(format!("attestation manifest: {error}")))
}

fn content_ref(root: &cap_std::fs::Dir, name: &str, maximum: u64) -> crate::failures::Result<String> {
    Ok(crate::codec::content_ref_from_bytes(&super::measure::read(root, name, maximum)?))
}

/// The runtime output's `bin/molten` and the attested candidate's `bin/molten` are the bytes the
/// binding names.
fn require_executable(
    store: &dyn Store,
    runtime: &cap_std::fs::Dir,
    manifest: &molten_core::startup_binding::attestation::Manifest,
) -> crate::failures::Result<()> {
    let candidate = store.open(std::path::Path::new(&manifest.candidate))?;
    for (label, output) in [("runtime", runtime), ("candidate", &candidate)] {
        if super::measure::selected_executable_ref(output)? != manifest.executable_ref {
            return Err(super::invalid(format!("{label} executable differs from the attested candidate")));
        }
    }
    Ok(())
}
