//! Pure `#![no_std]` `.npkg v3` decision-gate bundle admission parity model (`NLD1` proof-replay
//! port, fail-closed `.unpkg` rejection, and Rust-vs-`.npkg v3` decision parity, Zero-Trust `t9`).
//!
//! # Honest Scope & Explicit Non-Claims
//! - Mechanical `#![no_std]` lowering and Lean 4.35 theorem proving run out-of-repo in
//!   `OnixResearch/noble-lang` (`tools/noble-nostd-to-nssa`) per
//!   `admit-npkg-v3-fleet-security-tcb`.
//! - `molten-capability-authority-core` hosts the pure `#![no_std]` bundle admission gate,
//!   deterministic `NLD1` proof-replay port ([`NoStdLeanKernelReplayPort`]), fail-closed default
//!   [`UnwiredNoStdLeanKernelPort`], active-kernel preservation controller, and Rust-vs-`.npkg v3`
//!   decision-parity checker. It performs ZERO cryptographic or Lean-kernel theater in-crate.

mod corpus;
mod engine;

pub use corpus::CANONICAL_DECISION_PARITY_PROBES;
pub use corpus::DecisionGateOutcome;
pub use corpus::DecisionGateProbe;
pub use corpus::LoweredDecisionGatePort;
pub use corpus::evaluate_rust_decision_gate_probe;
pub use corpus::verify_rust_vs_npkg_decision_parity;
pub use engine::AdmittedDecisionGateBundle;
pub use engine::DecisionGateKernelController;
pub use engine::DecisionGateProofAdmissionReceipt;
pub use engine::admit_decision_gate_npkg_v3_bundle;
pub use engine::compute_nld1_proof_digest_ref;

/// Canonical schema tag for [`DecisionGateProofAdmissionReceipt`].
pub const DECISION_GATE_PROOF_ADMISSION_SCHEMA: &str = "molten.authority.npkg-v3-decision-gate-admission-receipt.v1";
/// Maximum byte length of an `NLD1` proof transcript payload evaluated by admission.
pub const MAX_NLD1_PROOF_BYTES: usize = 262_144;

/// Mandatory Lean 4.35 theorem identifiers required in every lowered authority decision-gate
/// `.npkg v3` bundle.
pub const REQUIRED_DECISION_GATE_LEAN_THEOREMS: [&str; 4] = [
    "aspen.authority.anti_lockout_break_glass_local_recovery",
    "aspen.authority.non_escalation_attenuation_and_ttl",
    "aspen.authority.two_phase_audit_to_enforce_gate",
    "aspen.authority.protected_rescue_allowlist_invariance",
];

/// Explicit non-claims bound into every [`DecisionGateProofAdmissionReceipt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum NpkgV3DecisionGateNonClaim {
    Lean435LoweringAndProvingRunInNobleLangRepo,
    RequiresAdmittedNoStdLeanKernelReplayPort,
    ZeroInCrateProofForgeryOrCryptoTheater,
    StaticBreakGlassLocalRecoveryUnaffectedByBundleDenial,
}

impl NpkgV3DecisionGateNonClaim {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lean435LoweringAndProvingRunInNobleLangRepo => {
                "lean-4.35-lowering-and-proving-run-in-OnixResearch/noble-lang:tools/noble-nostd-to-nssa"
            }
            Self::RequiresAdmittedNoStdLeanKernelReplayPort => "requires-admitted-no-std-lean-kernel-nld1-replay-port",
            Self::ZeroInCrateProofForgeryOrCryptoTheater => "zero-in-crate-proof-forgery-or-crypto-theater",
            Self::StaticBreakGlassLocalRecoveryUnaffectedByBundleDenial => {
                "static-break-glass-local-recovery-unaffected-by-bundle-denial"
            }
        }
    }
}

/// Complete non-claim list attached to `.npkg v3` decision-gate bundle admissions.
pub const NPKG_V3_DECISION_GATE_NON_CLAIMS: [NpkgV3DecisionGateNonClaim; 4] = [
    NpkgV3DecisionGateNonClaim::Lean435LoweringAndProvingRunInNobleLangRepo,
    NpkgV3DecisionGateNonClaim::RequiresAdmittedNoStdLeanKernelReplayPort,
    NpkgV3DecisionGateNonClaim::ZeroInCrateProofForgeryOrCryptoTheater,
    NpkgV3DecisionGateNonClaim::StaticBreakGlassLocalRecoveryUnaffectedByBundleDenial,
];

/// Untrusted fat `x86_64`+`aarch64` `.npkg v3` decision-gate bundle submitted for `NoStdLeanKernel`
/// (`NLD1`) admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionGateNpkgV3Bundle {
    pub schema: alloc::string::String,
    pub artifact_kind: molten_core::fabric_transport::hybrid_pq::BundleArtifactKind,
    pub bundle_digest_ref: alloc::string::String,
    pub proof_format_magic: alloc::string::String,
    pub proof_bytes: alloc::vec::Vec<u8>,
    pub proof_digest_ref: alloc::string::String,
    pub lean_kernel_version: alloc::string::String,
    pub lean_kernel_digest_ref: alloc::string::String,
    pub arch_slices: alloc::vec::Vec<molten_core::fabric_transport::hybrid_pq::TargetArchSlice>,
    pub proved_theorems: alloc::vec::Vec<alloc::string::String>,
}

/// Output returned by a wired [`NoStdLeanKernelReplayPort`] upon deterministic `NLD1` replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nld1ReplayVerification {
    pub verified_proof_digest_ref: alloc::string::String,
    pub verified_theorems: alloc::vec::Vec<alloc::string::String>,
    pub replay_elapsed_us: u64,
}

/// Exact typed fail-closed denial reasons for `.npkg v3` decision-gate admission and parity.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum NpkgGateError {
    UnprovedUnpkgRejected,
    InvalidBundleSchema,
    InvalidBundleDigestRef,
    InvalidProofMagic,
    ProofBytesOutOfBounds,
    InvalidProofDigestRef,
    TamperedNld1Proof,
    LeanKernelVersionMismatch,
    LeanKernelDigestMismatch,
    MissingFatArchSlice,
    MissingRequiredLeanTheorem(&'static str),
    UnwiredLeanKernelPort,
    Nld1ReplayFailed(alloc::string::String),
    Nld1ReplayBudgetExceeded {
        elapsed_us: u64,
        max_us: u64,
    },
    DecisionParityDivergence {
        probe_id: &'static str,
        expected: DecisionGateOutcome,
        actual: DecisionGateOutcome,
    },
}

impl core::fmt::Display for NpkgGateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnprovedUnpkgRejected => f.write_str("unproved .unpkg decision-gate bundle denied fail-closed"),
            Self::InvalidBundleSchema => f.write_str("unsupported .npkg v3 bundle schema"),
            Self::InvalidBundleDigestRef => f.write_str("bundle_digest_ref must be a canonical blake3 ref"),
            Self::InvalidProofMagic => f.write_str("proof_format_magic must equal NLD1"),
            Self::ProofBytesOutOfBounds => f.write_str("NLD1 proof transcript bytes are empty or exceed bound"),
            Self::InvalidProofDigestRef => f.write_str("proof_digest_ref must be a canonical blake3 ref"),
            Self::TamperedNld1Proof => f.write_str("NLD1 proof transcript digest mismatch (tampered proof)"),
            Self::LeanKernelVersionMismatch => f.write_str("Lean kernel version must equal lean-4.35"),
            Self::LeanKernelDigestMismatch => f.write_str("Lean kernel digest does not match pinned TCB kernel"),
            Self::MissingFatArchSlice => f.write_str("fat .npkg v3 bundle must include both x86_64 and aarch64 slices"),
            Self::MissingRequiredLeanTheorem(thm) => {
                write!(f, "bundle is missing required Lean 4.35 theorem `{thm}`")
            }
            Self::UnwiredLeanKernelPort => {
                f.write_str("NoStdLeanKernel NLD1 proof-replay port is unwired (fail-closed)")
            }
            Self::Nld1ReplayFailed(reason) => write!(f, "NoStdLeanKernel NLD1 proof replay failed: {reason}"),
            Self::Nld1ReplayBudgetExceeded { elapsed_us, max_us } => {
                write!(f, "NLD1 proof replay latency {elapsed_us}us exceeds hard ceiling {max_us}us")
            }
            Self::DecisionParityDivergence {
                probe_id,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "Rust vs .npkg v3 decision parity diverged on `{probe_id}`: expected {expected:?}, got {actual:?}"
                )
            }
        }
    }
}

impl core::error::Error for NpkgGateError {}

/// In-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) replay port supplied by `noble-lang` runtime
/// shells (`molten-authority-shell` / `molten-node-host`).
pub trait NoStdLeanKernelReplayPort {
    /// Returns `true` ONLY when backed by a real Lean 4.35 `NoStdLeanKernel` `NLD1` replayer.
    fn is_verified_lean_435_kernel(&self) -> bool;

    /// Replays the `NLD1` proof transcript in `bundle` against `expected_lean_kernel_digest_ref`.
    fn replay_nld1_proof(
        &self,
        bundle: &DecisionGateNpkgV3Bundle,
        expected_lean_kernel_digest_ref: &str,
    ) -> core::result::Result<Nld1ReplayVerification, NpkgGateError>;
}

/// Fail-closed default [`NoStdLeanKernelReplayPort`] denying bundle admission until a real
/// `NoStdLeanKernel` adapter is wired.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredNoStdLeanKernelPort;

impl NoStdLeanKernelReplayPort for UnwiredNoStdLeanKernelPort {
    fn is_verified_lean_435_kernel(&self) -> bool {
        false
    }

    fn replay_nld1_proof(
        &self,
        _bundle: &DecisionGateNpkgV3Bundle,
        _expected_lean_kernel_digest_ref: &str,
    ) -> core::result::Result<Nld1ReplayVerification, NpkgGateError> {
        Err(NpkgGateError::UnwiredLeanKernelPort)
    }
}
