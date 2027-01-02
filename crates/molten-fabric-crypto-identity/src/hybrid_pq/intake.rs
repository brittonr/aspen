//! Redacted session keys and fail-closed `.npkg v3` crypto bundle admission.

use molten_core::fabric_transport::Nld1BundleReplayVerifierPort;
pub use molten_core::fabric_transport::VerifiedNpkgV3Bundle;

const NLD1_MAGIC_BYTES: &[u8; 4] = b"NLD1";

/// Redacted 32-byte key container that zeroes key bytes on drop without `unsafe`.
#[derive(Clone, PartialEq, Eq)]
pub struct RedactedSessionKey32([u8; 32]);

impl RedactedSessionKey32 {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for RedactedSessionKey32 {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            *byte = 0;
        }
        core::hint::black_box(&self.0);
    }
}

impl core::fmt::Debug for RedactedSessionKey32 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("RedactedSessionKey32([REDACTED])")
    }
}

/// Raw fat `x86_64`+`aarch64` `.npkg v3` crypto bundle artifact presented for admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpkgV3BundleEnvelope {
    pub descriptor: molten_core::fabric_transport::NpkgV3BundleDescriptor,
    pub bundle_bytes: Vec<u8>,
    pub nld1_proof_bytes: Vec<u8>,
}

/// Port interface to the in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) proof replayer.
///
/// Returning `Ok(elapsed_us)` attests that the `NLD1` proof stream replayed cleanly against
/// `bundle_bytes` and `expected_lean_kernel_digest_ref`. Any replay failure MUST return
/// `Err(HybridPqIssue)` (typically [`HybridPqIssue::Nld1ReplayFailed`]).
pub trait NoStdLeanKernelPort {
    fn replay_nld1_proof(
        &self,
        bundle_bytes: &[u8],
        nld1_proof_bytes: &[u8],
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue>;
}

/// Non-constructible proof-verified `.npkg v3` crypto bundle admitted for `IrohPeerMesh` hybrid
/// PQ sessions.
///
/// Minted exclusively by [`admit_npkg_v3_key_bundle`] via [`NoStdLeanKernelPort`]:
///
/// ```compile_fail,E0451
/// use molten_fabric_crypto_identity::hybrid_pq::AdmittedNpkgV3KeyBundle;
///
/// fn forge(verified_bundle: molten_core::fabric_transport::VerifiedNpkgV3Bundle) {
///     let _ = AdmittedNpkgV3KeyBundle {
///         verified_bundle,
///         _private: (),
///     };
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedNpkgV3KeyBundle {
    verified_bundle: VerifiedNpkgV3Bundle,
    _private: (),
}

impl AdmittedNpkgV3KeyBundle {
    #[must_use]
    pub const fn verified_bundle(&self) -> &VerifiedNpkgV3Bundle {
        &self.verified_bundle
    }

    #[must_use]
    pub const fn descriptor(&self) -> &molten_core::fabric_transport::NpkgV3BundleDescriptor {
        self.verified_bundle.descriptor()
    }

    #[must_use]
    pub fn expected_lean_kernel_digest_ref(&self) -> &str {
        self.verified_bundle.expected_lean_kernel_digest_ref()
    }

    #[must_use]
    pub const fn replay_elapsed_us(&self) -> u64 {
        self.verified_bundle.replay_elapsed_us()
    }
}

struct EnvelopeReplayAdapter<'a> {
    verifier: &'a dyn NoStdLeanKernelPort,
    bundle_bytes: &'a [u8],
    nld1_proof_bytes: &'a [u8],
}

impl Nld1BundleReplayVerifierPort for EnvelopeReplayAdapter<'_> {
    fn verify_nld1_replay(
        &self,
        _bundle: &molten_core::fabric_transport::NpkgV3BundleDescriptor,
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue> {
        self.verifier
            .replay_nld1_proof(self.bundle_bytes, self.nld1_proof_bytes, expected_lean_kernel_digest_ref)
    }
}

/// Admit a fat `x86_64`+`aarch64` `.npkg v3` crypto bundle fail-closed via `NoStdLeanKernel`.
///
/// Rejects `.unpkg`, mismatched bundle/proof BLAKE3 digests, corrupted `NLD1` magic, missing
/// architecture slices, wrong Lean 4.35 digest, or exceeded replay budget.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn admit_npkg_v3_key_bundle(
    envelope: &NpkgV3BundleEnvelope,
    verifier: &dyn NoStdLeanKernelPort,
    expected_lean_kernel_digest_ref: &str,
) -> Result<AdmittedNpkgV3KeyBundle, molten_core::fabric_transport::HybridPqIssue> {
    match envelope.descriptor.artifact_kind {
        molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved => {
            return Err(molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected);
        }
        molten_core::fabric_transport::BundleArtifactKind::NpkgV3 => {}
    }
    if envelope.bundle_bytes.is_empty() {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidBundleDigest);
    }
    if !envelope.nld1_proof_bytes.starts_with(NLD1_MAGIC_BYTES) {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidProofMagic);
    }
    let observed_bundle_digest = molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&envelope.bundle_bytes);
    if observed_bundle_digest != envelope.descriptor.bundle_digest_ref {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidBundleDigest);
    }
    let observed_proof_digest = molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&envelope.nld1_proof_bytes);
    if observed_proof_digest != envelope.descriptor.proof_digest_ref {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidProofDigest);
    }

    let adapter = EnvelopeReplayAdapter {
        verifier,
        bundle_bytes: &envelope.bundle_bytes,
        nld1_proof_bytes: &envelope.nld1_proof_bytes,
    };
    let verified_bundle = molten_core::fabric_transport::validate_npkg_v3_crypto_bundle(
        &envelope.descriptor,
        expected_lean_kernel_digest_ref,
        &adapter,
    )?;

    debug_assert_eq!(observed_bundle_digest, envelope.descriptor.bundle_digest_ref);
    debug_assert_eq!(observed_proof_digest, envelope.descriptor.proof_digest_ref);
    Ok(AdmittedNpkgV3KeyBundle {
        verified_bundle,
        _private: (),
    })
}
