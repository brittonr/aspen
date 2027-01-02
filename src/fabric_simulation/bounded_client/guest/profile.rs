// Textual part of `controls`: the versioned single-vCPU ChaosControl guest profile. The
// `molten-chaoscontrol-guest` Nix package measures the guest node binary, its runtime-only closure
// and the closure image with BLAKE3 and signs that manifest with a disposable experimental key;
// ChaosControl supplies the kernel. A verified manifest is identity data only: it is not guest
// execution, campaign qualification or production trust.

use super::*;

mod consts {
    pub const GUEST_PROFILE: &str = "chaoscontrol-three-guest-raft-v1";
    pub const GUEST_CLOSURE_SCHEMA: &str = "molten.chaoscontrol-guest-closure.v1";
    pub const GUEST_KERNEL_SCHEMA: &str = "molten.chaoscontrol-guest-kernel.v1";
    pub const GUEST_SIGNING_PROFILE: &str = "disposable-experimental-ed25519-v1";
    pub const GUEST_ENTRY_TEST: &str = "fabric_consistency::raft::live_process::guest::chaoscontrol_guest_node";
    pub const GUEST_KERNEL_ATTRIBUTE: &str = "net-vmlinux";
    pub const GUEST_VCPUS: u32 = 1;
    pub const MAX_GUEST_MANIFEST_BYTES: usize = 65_536;
    /// Claims a disposable-key guest manifest never makes.
    pub const GUEST_NON_CLAIMS: [&str; 6] = [
        "production-trust",
        "operator-trust-root",
        "signing-key-custody",
        "guest-execution",
        "campaign-qualification",
        "snapshot-backed-replay",
    ];
}

pub use self::consts::*;
const ED25519_PUBLIC_KEY_BYTES: usize = 32;
const ED25519_SIGNATURE_BYTES: usize = 64;

/// One measured file of the guest package: its package-relative path, raw-byte BLAKE3 ref and size.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestArtifact {
    pub path: String,
    pub blake3: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestClosureManifest {
    pub schema: String,
    pub profile: String,
    pub vcpus_per_guest: u32,
    pub source_revision: String,
    pub source_ref: String,
    pub entry_test: String,
    pub binary: GuestArtifact,
    pub image: GuestArtifact,
    pub closure: GuestArtifact,
    pub closure_paths: u64,
    pub signing_profile: String,
    pub non_claims: Vec<String>,
}

/// The ChaosControl kernel a campaign boots, measured from that repository's own artifact.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestKernelBinding {
    pub schema: String,
    pub chaoscontrol_revision: String,
    pub attribute: String,
    pub kernel: GuestArtifact,
}

/// Source identities of the guest adapter, oracle, workload schema, property catalog and
/// workload generator, measured from the compiled source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSourceBindings {
    pub adapter_ref: String,
    pub oracle_ref: String,
    pub workload_schema_ref: String,
    pub property_catalog_ref: String,
    pub generator_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestClosureSignature<'a> {
    pub public_key_hex: &'a str,
    pub signature_hex: &'a str,
}

/// Verify the disposable-key signature over the exact manifest bytes, then admit the manifest.
// r[impl molten.chaoscontrol_client.guest_boundary]
pub fn verify_guest_closure(
    manifest_bytes: &[u8],
    signature: GuestClosureSignature<'_>,
) -> crate::failures::Result<GuestClosureManifest> {
    if manifest_bytes.len() > MAX_GUEST_MANIFEST_BYTES {
        return Err(crate::failures::Failure::invalid_harness("guest closure manifest exceeds its byte bound"));
    }
    let public_key = fixed_hex::<ED25519_PUBLIC_KEY_BYTES>(
        signature.public_key_hex,
        crate::codec::FieldLabel("guest signing public key"),
    )?;
    let signature = fixed_hex::<ED25519_SIGNATURE_BYTES>(
        signature.signature_hex,
        crate::codec::FieldLabel("guest manifest signature"),
    )?;
    // pqc-interop-quarantine: ChaosControl guest closure manifest Ed25519 verification pending
    // ML-DSA-87 guest migration
    let key = ed25519_dalek::VerifyingKey::from_bytes(&public_key)
        .map_err(|_| crate::failures::Failure::invalid_harness("guest signing public key is not a valid point"))?;
    // pqc-interop-quarantine: ChaosControl guest closure manifest Ed25519 verification pending
    // ML-DSA-87 guest migration
    key.verify_strict(manifest_bytes, &ed25519_dalek::Signature::from_bytes(&signature))
        .map_err(|_| crate::failures::Failure::invalid_harness("guest manifest signature does not verify"))?;
    let manifest: GuestClosureManifest = serde_json::from_slice(manifest_bytes)
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("guest closure manifest: {error}")))?;
    validate_manifest(&manifest)?;
    debug_assert!(manifest_bytes.len() <= MAX_GUEST_MANIFEST_BYTES);
    debug_assert_eq!(manifest.schema, GUEST_CLOSURE_SCHEMA);
    Ok(manifest)
}

fn validate_manifest(manifest: &GuestClosureManifest) -> crate::failures::Result<()> {
    let is_identity_valid = manifest.schema == GUEST_CLOSURE_SCHEMA && manifest.profile == GUEST_PROFILE;
    let is_binding_valid = manifest.entry_test == GUEST_ENTRY_TEST && manifest.signing_profile == GUEST_SIGNING_PROFILE;
    if !is_identity_valid || !is_binding_valid {
        return Err(crate::failures::Failure::invalid_harness("unsupported guest closure schema, profile or entry"));
    }
    if GUEST_NON_CLAIMS.iter().any(|claim| !manifest.non_claims.iter().any(|value| value == claim)) {
        return Err(crate::failures::Failure::invalid_harness("guest closure manifest omits a required non-claim"));
    }
    if manifest.closure_paths == 0 {
        return Err(crate::failures::Failure::invalid_harness("guest runtime closure is empty"));
    }
    crate::codec::validate_content_ref(&manifest.source_ref)?;
    for artifact in [&manifest.binary, &manifest.image, &manifest.closure] {
        validate_artifact(artifact)?;
    }
    Ok(())
}

pub fn decode_guest_kernel(bytes: &[u8]) -> crate::failures::Result<GuestKernelBinding> {
    if bytes.len() > MAX_GUEST_MANIFEST_BYTES {
        return Err(crate::failures::Failure::invalid_harness("guest kernel binding exceeds its byte bound"));
    }
    let binding: GuestKernelBinding = serde_json::from_slice(bytes)
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("guest kernel binding: {error}")))?;
    if binding.schema != GUEST_KERNEL_SCHEMA || binding.attribute != GUEST_KERNEL_ATTRIBUTE {
        return Err(crate::failures::Failure::invalid_harness("unsupported guest kernel schema or attribute"));
    }
    if !molten_core::release_dependency::is_exact_revision(&binding.chaoscontrol_revision) {
        return Err(crate::failures::Failure::invalid_harness("guest kernel needs an immutable ChaosControl revision"));
    }
    validate_artifact(&binding.kernel)?;
    Ok(binding)
}

fn validate_artifact(artifact: &GuestArtifact) -> crate::failures::Result<()> {
    let is_relative = !artifact.path.is_empty()
        && !artifact.path.starts_with('/')
        && artifact.path.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    if !is_relative || artifact.bytes == 0 {
        return Err(crate::failures::Failure::invalid_harness("guest artifact needs a nonempty package-relative path"));
    }
    crate::codec::validate_content_ref(&artifact.blake3)
}

fn fixed_hex<const N: usize>(text: &str, label: crate::codec::FieldLabel<'_>) -> crate::failures::Result<[u8; N]> {
    let bytes = hex::decode(text.trim())
        .map_err(|_| crate::failures::Failure::invalid_harness(format!("{} is not hexadecimal", label.0)))?;
    <[u8; N]>::try_from(bytes.as_slice())
        .map_err(|_| crate::failures::Failure::invalid_harness(format!("{} has the wrong length", label.0)))
}

/// Source text of the independent oracle and the property catalog, embedded once: native and
/// guest build bindings measure these same copies.
pub(crate) const ORACLE_SOURCE: &str = include_str!("../oracle.rs");
pub(crate) const PROPERTY_CATALOG_SOURCE: &str = include_str!("../controls.rs");

/// Guest adapter, oracle, schema, property-catalog and generator identities of this build.
pub fn guest_source_bindings() -> crate::failures::Result<GuestSourceBindings> {
    Ok(GuestSourceBindings {
        adapter_ref: source_ref(include_str!("../../../fabric_consistency/raft/live_process/guest/node.rs"))?,
        oracle_ref: source_ref(ORACLE_SOURCE)?,
        workload_schema_ref: source_ref(include_str!(
            "../../../fabric_consistency/chaoscontrol/conformance/cohort/membership.rs"
        ))?,
        property_catalog_ref: source_ref(PROPERTY_CATALOG_SOURCE)?,
        generator_ref: source_ref(include_str!("../../../fabric_consistency/raft/live_process/guest/workload.rs"))?,
    })
}

fn source_ref(source: &str) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("molten-client-source-v1", vec![crate::codec::string(source)]))
}

/// Preflight identities of this profile: Aspen-measured binary, image and closure, the
/// ChaosControl kernel, and the source bindings. Empty blockers remain preflight only.
pub fn guest_dependencies(
    manifest: &GuestClosureManifest,
    kernel: &GuestKernelBinding,
    sources: GuestSourceBindings,
) -> GuestDependencies {
    GuestDependencies {
        vcpus_per_guest: manifest.vcpus_per_guest,
        source_revision: manifest.source_revision.clone(),
        source_ref: manifest.source_ref.clone(),
        binary_ref: Some(manifest.binary.blake3.clone()),
        image_ref: Some(manifest.image.blake3.clone()),
        kernel_ref: Some(kernel.kernel.blake3.clone()),
        dependency_closure_ref: Some(manifest.closure.blake3.clone()),
        adapter_ref: sources.adapter_ref,
        oracle_ref: sources.oracle_ref,
        workload_schema_ref: sources.workload_schema_ref,
        property_catalog_ref: sources.property_catalog_ref,
        generator_ref: sources.generator_ref,
    }
}
