//! Non-constructible `.npkg v3` bundle proof witness and verifier port.

use alloc::string::ToString;

use super::*;

/// Verifier port for `#![no_std]` `NoStdLeanKernel` (`NLD1`) proof replay.
///
/// Returning `Ok(elapsed_us)` attests that the `NLD1` proof stream replayed cleanly against
/// `bundle` and `expected_lean_kernel_digest_ref` in `elapsed_us` microseconds. Any verification
/// failure MUST return `Err(HybridPqIssue)` (typically [`HybridPqIssue::Nld1ReplayFailed`]).
pub trait Nld1BundleReplayVerifierPort {
    fn verify_nld1_replay(
        &self,
        bundle: &NpkgV3BundleDescriptor,
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, HybridPqIssue>;
}

/// Fail-closed default [`Nld1BundleReplayVerifierPort`] denying bundle admission until a real
/// `NoStdLeanKernel` adapter is wired.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredNld1BundleReplayVerifier;

impl Nld1BundleReplayVerifierPort for UnwiredNld1BundleReplayVerifier {
    fn verify_nld1_replay(
        &self,
        _bundle: &NpkgV3BundleDescriptor,
        _expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, HybridPqIssue> {
        Err(HybridPqIssue::Nld1ReplayFailed)
    }
}

/// Non-constructible proof witness attesting that a fat `x86_64`+`aarch64` `.npkg v3` crypto
/// bundle descriptor passed metadata checks, `NoStdLeanKernel` (`NLD1`) proof replay through a
/// [`Nld1BundleReplayVerifierPort`], and the `<= 5 ms` replay latency ceiling.
///
/// Callers outside this module cannot forge or deserialize a `VerifiedNpkgV3Bundle`:
///
/// ```compile_fail,E0451
/// use molten_core::fabric_transport::{
///     BundleArtifactKind, NpkgV3BundleDescriptor, VerifiedNpkgV3Bundle,
/// };
///
/// let _forged = VerifiedNpkgV3Bundle {
///     descriptor: NpkgV3BundleDescriptor {
///         schema: String::new(),
///         artifact_kind: BundleArtifactKind::NpkgV3,
///         bundle_digest_ref: String::new(),
///         proof_format_magic: String::new(),
///         proof_digest_ref: String::new(),
///         lean_kernel_version: String::new(),
///         lean_kernel_digest_ref: String::new(),
///         arch_slices: Vec::new(),
///         proved_algorithms: Vec::new(),
///     },
///     expected_lean_kernel_digest_ref: String::new(),
///     replay_elapsed_us: 0,
///     _private: (),
/// };
/// ```
///
/// ```compile_fail
/// use molten_core::fabric_transport::VerifiedNpkgV3Bundle;
///
/// fn try_parse<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
/// let _ = try_parse::<VerifiedNpkgV3Bundle>("forged");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedNpkgV3Bundle {
    descriptor: NpkgV3BundleDescriptor,
    expected_lean_kernel_digest_ref: alloc::string::String,
    replay_elapsed_us: u64,
    _private: (),
}

impl VerifiedNpkgV3Bundle {
    #[must_use]
    pub const fn descriptor(&self) -> &NpkgV3BundleDescriptor {
        &self.descriptor
    }

    #[must_use]
    pub fn expected_lean_kernel_digest_ref(&self) -> &str {
        &self.expected_lean_kernel_digest_ref
    }

    #[must_use]
    pub const fn replay_elapsed_us(&self) -> u64 {
        self.replay_elapsed_us
    }

    #[must_use]
    pub const fn within_target_replay_budget(&self) -> bool {
        self.replay_elapsed_us <= TARGET_NLD1_REPLAY_BUDGET_US
    }
}

/// Validate a fat `x86_64`+`aarch64` `.npkg v3` crypto bundle descriptor fail-closed through
/// `verifier` and mint a non-constructible [`VerifiedNpkgV3Bundle`] proof witness.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn validate_npkg_v3_crypto_bundle(
    bundle: &NpkgV3BundleDescriptor,
    expected_lean_kernel_digest_ref: &str,
    verifier: &dyn Nld1BundleReplayVerifierPort,
) -> Result<VerifiedNpkgV3Bundle, HybridPqIssue> {
    match bundle.artifact_kind {
        BundleArtifactKind::UnpkgUnproved => return Err(HybridPqIssue::UnprovedUnpkgRejected),
        BundleArtifactKind::NpkgV3 => {}
    }
    if bundle.schema != NPKG_V3_BUNDLE_SCHEMA {
        return Err(HybridPqIssue::InvalidBundleSchema);
    }
    if !crate::shared::is_canonical_blake3_ref(&bundle.bundle_digest_ref) {
        return Err(HybridPqIssue::InvalidBundleDigest);
    }
    if bundle.proof_format_magic != NPKG_V3_PROOF_MAGIC {
        return Err(HybridPqIssue::InvalidProofMagic);
    }
    if !crate::shared::is_canonical_blake3_ref(&bundle.proof_digest_ref) {
        return Err(HybridPqIssue::InvalidProofDigest);
    }
    if bundle.lean_kernel_version != NO_STD_LEAN_KERNEL_VERSION {
        return Err(HybridPqIssue::LeanKernelVersionMismatch);
    }
    if !crate::shared::is_canonical_blake3_ref(expected_lean_kernel_digest_ref)
        || bundle.lean_kernel_digest_ref != expected_lean_kernel_digest_ref
    {
        return Err(HybridPqIssue::LeanKernelDigestMismatch);
    }
    let has_x86_64 = bundle.arch_slices.contains(&TargetArchSlice::X86_64);
    let has_aarch64 = bundle.arch_slices.contains(&TargetArchSlice::Aarch64);
    if !has_x86_64 || !has_aarch64 {
        return Err(HybridPqIssue::MissingArchSlice);
    }
    for required_alg in REQUIRED_NPKG_V3_ALGORITHMS {
        if !bundle.proved_algorithms.iter().any(|alg| alg == required_alg) {
            return Err(HybridPqIssue::MissingProvedAlgorithm);
        }
    }

    let replay_elapsed_us = verifier.verify_nld1_replay(bundle, expected_lean_kernel_digest_ref)?;
    if replay_elapsed_us > MAX_NLD1_REPLAY_BUDGET_US {
        return Err(HybridPqIssue::Nld1ReplayBudgetExceeded);
    }
    debug_assert_eq!(bundle.schema, NPKG_V3_BUNDLE_SCHEMA);
    debug_assert!(replay_elapsed_us <= MAX_NLD1_REPLAY_BUDGET_US);

    Ok(VerifiedNpkgV3Bundle {
        descriptor: bundle.clone(),
        expected_lean_kernel_digest_ref: expected_lean_kernel_digest_ref.to_string(),
        replay_elapsed_us,
        _private: (),
    })
}
