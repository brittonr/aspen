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

/// Canonical Preserves proof-admission receipt emitted when an `.npkg v3` decision-gate bundle
/// passes `NoStdLeanKernel` (`NLD1`) replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionGateProofAdmissionReceipt {
    pub schema: alloc::string::String,
    pub bundle_digest_ref: alloc::string::String,
    pub proof_digest_ref: alloc::string::String,
    pub lean_kernel_digest_ref: alloc::string::String,
    pub verified_theorems: alloc::vec::Vec<alloc::string::String>,
    pub replay_elapsed_us: u64,
    pub within_target_budget: bool,
    pub non_claims: alloc::vec::Vec<NpkgV3DecisionGateNonClaim>,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Non-constructible proof witness representing a `NoStdLeanKernel`-admitted fat `.npkg v3`
/// authority decision-gate bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedDecisionGateBundle {
    bundle_digest_ref: alloc::string::String,
    proof_digest_ref: alloc::string::String,
    lean_kernel_digest_ref: alloc::string::String,
    verified_theorems: alloc::vec::Vec<alloc::string::String>,
    replay_elapsed_us: u64,
    receipt: DecisionGateProofAdmissionReceipt,
}

impl AdmittedDecisionGateBundle {
    #[must_use]
    pub fn bundle_digest_ref(&self) -> &str {
        &self.bundle_digest_ref
    }

    #[must_use]
    pub fn proof_digest_ref(&self) -> &str {
        &self.proof_digest_ref
    }

    #[must_use]
    pub fn lean_kernel_digest_ref(&self) -> &str {
        &self.lean_kernel_digest_ref
    }

    #[must_use]
    pub fn verified_theorems(&self) -> &[alloc::string::String] {
        &self.verified_theorems
    }

    #[must_use]
    pub const fn replay_elapsed_us(&self) -> u64 {
        self.replay_elapsed_us
    }

    #[must_use]
    pub const fn receipt(&self) -> &DecisionGateProofAdmissionReceipt {
        &self.receipt
    }
}

/// Computes the canonical `blake3:` digest of raw `NLD1` proof transcript bytes.
#[must_use]
pub fn compute_nld1_proof_digest_ref(proof_bytes: &[u8]) -> alloc::string::String {
    let val = molten_preserves_core::build::record("nld1-proof-transcript-v1", alloc::vec![
        molten_preserves_core::model::PackedValue::ByteString(proof_bytes.to_vec())
    ]);
    molten_preserves_core::build::canonical_hash(&val)
}

/// Admits a fat `x86_64`+`aarch64` `.npkg v3` decision-gate bundle through `kernel_port`
/// fail-closed.
// r[impl molten.authority.npkg_v3_decision_gate_lowering]
pub fn admit_decision_gate_npkg_v3_bundle(
    bundle: &DecisionGateNpkgV3Bundle,
    expected_lean_kernel_digest_ref: &str,
    kernel_port: &dyn NoStdLeanKernelReplayPort,
) -> core::result::Result<AdmittedDecisionGateBundle, NpkgGateError> {
    validate_bundle_metadata_and_proof_integrity(bundle, expected_lean_kernel_digest_ref)?;
    if !kernel_port.is_verified_lean_435_kernel() {
        return Err(NpkgGateError::UnwiredLeanKernelPort);
    }

    let replay = kernel_port.replay_nld1_proof(bundle, expected_lean_kernel_digest_ref)?;
    if !molten_preserves_core::kamacite_v2::constant_time_eq(
        replay.verified_proof_digest_ref.as_bytes(),
        bundle.proof_digest_ref.as_bytes(),
    ) {
        return Err(NpkgGateError::TamperedNld1Proof);
    }
    if replay.replay_elapsed_us > molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US {
        return Err(NpkgGateError::Nld1ReplayBudgetExceeded {
            elapsed_us: replay.replay_elapsed_us,
            max_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US,
        });
    }
    for required_theorem in REQUIRED_DECISION_GATE_LEAN_THEOREMS {
        if !replay.verified_theorems.iter().any(|t| t == required_theorem) {
            return Err(NpkgGateError::MissingRequiredLeanTheorem(required_theorem));
        }
    }

    let mut verified_theorems = replay.verified_theorems;
    verified_theorems.sort();
    verified_theorems.dedup();
    let is_within_target_budget =
        replay.replay_elapsed_us <= molten_core::fabric_transport::hybrid_pq::TARGET_NLD1_REPLAY_BUDGET_US;

    let value =
        build_admission_receipt_value(bundle, &verified_theorems, replay.replay_elapsed_us, is_within_target_budget);
    let receipt = DecisionGateProofAdmissionReceipt {
        schema: alloc::string::String::from(DECISION_GATE_PROOF_ADMISSION_SCHEMA),
        bundle_digest_ref: bundle.bundle_digest_ref.clone(),
        proof_digest_ref: bundle.proof_digest_ref.clone(),
        lean_kernel_digest_ref: bundle.lean_kernel_digest_ref.clone(),
        verified_theorems: verified_theorems.clone(),
        replay_elapsed_us: replay.replay_elapsed_us,
        within_target_budget: is_within_target_budget,
        non_claims: NPKG_V3_DECISION_GATE_NON_CLAIMS.to_vec(),
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    };

    Ok(AdmittedDecisionGateBundle {
        bundle_digest_ref: bundle.bundle_digest_ref.clone(),
        proof_digest_ref: bundle.proof_digest_ref.clone(),
        lean_kernel_digest_ref: bundle.lean_kernel_digest_ref.clone(),
        verified_theorems,
        replay_elapsed_us: replay.replay_elapsed_us,
        receipt,
    })
}

fn build_admission_receipt_value(
    bundle: &DecisionGateNpkgV3Bundle,
    verified_theorems: &[alloc::string::String],
    replay_elapsed_us: u64,
    is_within_target_budget: bool,
) -> molten_preserves_core::model::PackedValue {
    let theorem_vals = verified_theorems.iter().map(molten_preserves_core::build::string).collect();
    let non_claim_vals = NPKG_V3_DECISION_GATE_NON_CLAIMS
        .iter()
        .map(|nc| molten_preserves_core::build::string(nc.as_str()))
        .collect();
    molten_preserves_core::build::record("npkg-v3-decision-gate-admission-receipt-v1", alloc::vec![
        molten_preserves_core::build::string(DECISION_GATE_PROOF_ADMISSION_SCHEMA),
        molten_preserves_core::build::record("bundle-digest-ref", alloc::vec![molten_preserves_core::build::string(
            &bundle.bundle_digest_ref
        )]),
        molten_preserves_core::build::record("proof-digest-ref", alloc::vec![molten_preserves_core::build::string(
            &bundle.proof_digest_ref
        )]),
        molten_preserves_core::build::record("lean-kernel-digest-ref", alloc::vec![
            molten_preserves_core::build::string(&bundle.lean_kernel_digest_ref)
        ]),
        molten_preserves_core::build::record("verified-theorems", alloc::vec![molten_preserves_core::build::sequence(
            theorem_vals
        )]),
        molten_preserves_core::build::record("replay-elapsed-us", alloc::vec![
            molten_preserves_core::build::u64_value(replay_elapsed_us)
        ]),
        molten_preserves_core::build::record("within-target-budget", alloc::vec![
            molten_preserves_core::build::bool_value(is_within_target_budget)
        ]),
        molten_preserves_core::build::record("non-claims", alloc::vec![molten_preserves_core::build::sequence(
            non_claim_vals
        )]),
    ])
}

/// Active decision-gate kernel controller guaranteeing that a denied `.unpkg` or tampered
/// `.npkg v3` bundle NEVER replaces the currently active verified kernel and NEVER disables
/// static Break-Glass Local Recovery.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecisionGateKernelController {
    active_bundle: Option<AdmittedDecisionGateBundle>,
}

impl DecisionGateKernelController {
    #[must_use]
    pub const fn new() -> Self {
        Self { active_bundle: None }
    }

    #[must_use]
    pub const fn active_bundle(&self) -> Option<&AdmittedDecisionGateBundle> {
        self.active_bundle.as_ref()
    }

    /// Structural Anti-Lockout invariant: static Break-Glass Local Recovery NEVER depends on
    /// dynamic `.npkg v3` bundle activation.
    #[must_use]
    pub const fn static_break_glass_recovery_available(&self) -> bool {
        true
    }

    /// Attempts to admit and activate `candidate`; on any error, leaves `active_bundle` intact.
    pub fn try_activate(
        &mut self,
        candidate: &DecisionGateNpkgV3Bundle,
        expected_lean_kernel_digest_ref: &str,
        kernel_port: &dyn NoStdLeanKernelReplayPort,
    ) -> core::result::Result<&AdmittedDecisionGateBundle, NpkgGateError> {
        let admitted = admit_decision_gate_npkg_v3_bundle(candidate, expected_lean_kernel_digest_ref, kernel_port)?;
        self.active_bundle = Some(admitted);
        // Safe: `self.active_bundle` was just assigned `Some(admitted)`.
        self.active_bundle.as_ref().ok_or(NpkgGateError::UnwiredLeanKernelPort)
    }
}

/// Canonical decision-gate parity probe evaluated identically by the pure Rust `#![no_std]` core
/// and a lowered `.npkg v3` kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionGateProbe {
    EphemeralLease {
        ttl_secs: u64,
        is_standing: bool,
        has_verified_attestation: bool,
    },
    RolloutPromote {
        has_clean_soak: bool,
        has_verified_break_glass_drill: bool,
    },
    ProtectedRescueExemption {
        unit_name: &'static str,
        is_verified_immutable_nix_store_digest: bool,
    },
}

/// Deterministic decision outcome checked for exact Rust-vs-`.npkg v3` parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionGateOutcome {
    Admit,
    Deny,
    ProtectedRescueExempt,
}

/// Port representing a lowered `.npkg v3` decision-gate evaluator for parity verification.
pub trait LoweredDecisionGatePort {
    fn evaluate_probe(&self, probe: DecisionGateProbe) -> DecisionGateOutcome;
}

/// Pure Rust `#![no_std]` reference evaluator for [`DecisionGateProbe`].
#[must_use]
pub fn evaluate_rust_decision_gate_probe(probe: DecisionGateProbe) -> DecisionGateOutcome {
    match probe {
        DecisionGateProbe::EphemeralLease {
            ttl_secs,
            is_standing,
            has_verified_attestation,
        } => {
            if !is_standing
                && has_verified_attestation
                && (1..=super::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS).contains(&ttl_secs)
            {
                DecisionGateOutcome::Admit
            } else {
                DecisionGateOutcome::Deny
            }
        }
        DecisionGateProbe::RolloutPromote {
            has_clean_soak,
            has_verified_break_glass_drill,
        } => {
            if has_clean_soak && has_verified_break_glass_drill {
                DecisionGateOutcome::Admit
            } else {
                DecisionGateOutcome::Deny
            }
        }
        DecisionGateProbe::ProtectedRescueExemption {
            unit_name,
            is_verified_immutable_nix_store_digest,
        } => {
            let is_rescue_match = is_verified_immutable_nix_store_digest
                && super::containment_witness::PROTECTED_RESCUE_ALLOWLIST.iter().any(|entry| match entry.unit_match {
                    super::containment_witness::ProtectedRescueUnitMatch::Exact(exact) => unit_name == exact,
                    super::containment_witness::ProtectedRescueUnitMatch::Prefix(prefix) => {
                        unit_name.starts_with(prefix)
                    }
                });
            if is_rescue_match {
                DecisionGateOutcome::ProtectedRescueExempt
            } else {
                DecisionGateOutcome::Deny
            }
        }
    }
}

/// Canonical corpus of positive & negative parity probes across all lowered security gates.
pub const CANONICAL_DECISION_PARITY_PROBES: [(&str, DecisionGateProbe); 8] = [
    ("lease-valid-600s", DecisionGateProbe::EphemeralLease {
        ttl_secs: 600,
        is_standing: false,
        has_verified_attestation: true,
    }),
    ("lease-over-ttl-901s", DecisionGateProbe::EphemeralLease {
        ttl_secs: 901,
        is_standing: false,
        has_verified_attestation: true,
    }),
    ("lease-standing-credential", DecisionGateProbe::EphemeralLease {
        ttl_secs: 300,
        is_standing: true,
        has_verified_attestation: true,
    }),
    ("lease-missing-attestation", DecisionGateProbe::EphemeralLease {
        ttl_secs: 300,
        is_standing: false,
        has_verified_attestation: false,
    }),
    ("rollout-complete-prerequisites", DecisionGateProbe::RolloutPromote {
        has_clean_soak: true,
        has_verified_break_glass_drill: true,
    }),
    ("rollout-missing-break-glass-drill", DecisionGateProbe::RolloutPromote {
        has_clean_soak: true,
        has_verified_break_glass_drill: false,
    }),
    ("rescue-exempt-verified-onixos-rescue-iroh", DecisionGateProbe::ProtectedRescueExemption {
        unit_name: "onixos-rescue-iroh.service",
        is_verified_immutable_nix_store_digest: true,
    }),
    ("rescue-deny-unverified-or-non-rescue-unit", DecisionGateProbe::ProtectedRescueExemption {
        unit_name: "demo-worker.service",
        is_verified_immutable_nix_store_digest: true,
    }),
];

/// Verifies deterministic input/output parity between the pure Rust `#![no_std]` decision gates
/// and a lowered `.npkg v3` bundle evaluator across [`CANONICAL_DECISION_PARITY_PROBES`].
// r[impl molten.authority.npkg_v3_decision_gate_lowering]
pub fn verify_rust_vs_npkg_decision_parity(
    _admitted_bundle: &AdmittedDecisionGateBundle,
    lowered_evaluator: &dyn LoweredDecisionGatePort,
) -> core::result::Result<(), NpkgGateError> {
    for (probe_id, probe) in CANONICAL_DECISION_PARITY_PROBES {
        let expected = evaluate_rust_decision_gate_probe(probe);
        let actual = lowered_evaluator.evaluate_probe(probe);
        if expected != actual {
            return Err(NpkgGateError::DecisionParityDivergence {
                probe_id,
                expected,
                actual,
            });
        }
    }
    Ok(())
}

fn validate_bundle_metadata_and_proof_integrity(
    bundle: &DecisionGateNpkgV3Bundle,
    expected_lean_kernel_digest_ref: &str,
) -> core::result::Result<(), NpkgGateError> {
    match bundle.artifact_kind {
        molten_core::fabric_transport::hybrid_pq::BundleArtifactKind::UnpkgUnproved => {
            return Err(NpkgGateError::UnprovedUnpkgRejected);
        }
        molten_core::fabric_transport::hybrid_pq::BundleArtifactKind::NpkgV3 => {}
    }
    if bundle.schema != molten_core::fabric_transport::hybrid_pq::NPKG_V3_BUNDLE_SCHEMA {
        return Err(NpkgGateError::InvalidBundleSchema);
    }
    if molten_preserves_core::identity::validate_ref(&bundle.bundle_digest_ref).is_err() {
        return Err(NpkgGateError::InvalidBundleDigestRef);
    }
    if bundle.proof_format_magic != molten_core::fabric_transport::hybrid_pq::NPKG_V3_PROOF_MAGIC {
        return Err(NpkgGateError::InvalidProofMagic);
    }
    if bundle.proof_bytes.is_empty() || bundle.proof_bytes.len() > MAX_NLD1_PROOF_BYTES {
        return Err(NpkgGateError::ProofBytesOutOfBounds);
    }
    if molten_preserves_core::identity::validate_ref(&bundle.proof_digest_ref).is_err() {
        return Err(NpkgGateError::InvalidProofDigestRef);
    }
    let computed_proof_digest = compute_nld1_proof_digest_ref(&bundle.proof_bytes);
    if !molten_preserves_core::kamacite_v2::constant_time_eq(
        computed_proof_digest.as_bytes(),
        bundle.proof_digest_ref.as_bytes(),
    ) {
        return Err(NpkgGateError::TamperedNld1Proof);
    }
    if bundle.lean_kernel_version != molten_core::fabric_transport::hybrid_pq::NO_STD_LEAN_KERNEL_VERSION {
        return Err(NpkgGateError::LeanKernelVersionMismatch);
    }
    if molten_preserves_core::identity::validate_ref(expected_lean_kernel_digest_ref).is_err()
        || !molten_preserves_core::kamacite_v2::constant_time_eq(
            bundle.lean_kernel_digest_ref.as_bytes(),
            expected_lean_kernel_digest_ref.as_bytes(),
        )
    {
        return Err(NpkgGateError::LeanKernelDigestMismatch);
    }
    if !bundle.arch_slices.contains(&molten_core::fabric_transport::hybrid_pq::TargetArchSlice::X86_64)
        || !bundle.arch_slices.contains(&molten_core::fabric_transport::hybrid_pq::TargetArchSlice::Aarch64)
    {
        return Err(NpkgGateError::MissingFatArchSlice);
    }
    for required_theorem in REQUIRED_DECISION_GATE_LEAN_THEOREMS {
        if !bundle.proved_theorems.iter().any(|t| t == required_theorem) {
            return Err(NpkgGateError::MissingRequiredLeanTheorem(required_theorem));
        }
    }
    Ok(())
}
