//! Admission controller, witness minting, and `NLD1` integrity validation for `.npkg v3`
//! decision-gate bundles.

use super::*;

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
    let receipt_ref = molten_preserves_core::build::canonical_hash(&value);
    debug_assert!(replay.replay_elapsed_us <= molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US);
    debug_assert!(!receipt_ref.is_empty());
    let receipt = DecisionGateProofAdmissionReceipt {
        schema: alloc::string::String::from(DECISION_GATE_PROOF_ADMISSION_SCHEMA),
        bundle_digest_ref: bundle.bundle_digest_ref.clone(),
        proof_digest_ref: bundle.proof_digest_ref.clone(),
        lean_kernel_digest_ref: bundle.lean_kernel_digest_ref.clone(),
        verified_theorems: verified_theorems.clone(),
        replay_elapsed_us: replay.replay_elapsed_us,
        within_target_budget: is_within_target_budget,
        non_claims: NPKG_V3_DECISION_GATE_NON_CLAIMS.to_vec(),
        receipt_ref,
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
    debug_assert!(!bundle.bundle_digest_ref.is_empty());
    debug_assert!(!verified_theorems.is_empty());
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
            molten_preserves_core::build::bool_value(molten_preserves_core::build::BooleanAtom::from(
                is_within_target_budget
            ))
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
    debug_assert!(!bundle.proof_bytes.is_empty());
    debug_assert_eq!(bundle.schema, molten_core::fabric_transport::hybrid_pq::NPKG_V3_BUNDLE_SCHEMA);
    Ok(())
}
