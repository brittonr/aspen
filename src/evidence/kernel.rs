//! The shell's binding of the `molten-evidence-proof-core` kernel's refusals.

/// Converts a kernel refusal into the shell's `Failure`, keeping its class and text: invalid
/// artifacts stay `InvalidHarness` and divergences stay `HarnessDivergence`.
pub(crate) fn evidence_failure(error: molten_evidence_proof_core::error::EvidenceError) -> crate::error::Failure {
    match error {
        molten_evidence_proof_core::error::EvidenceError::Invalid(message) => {
            crate::error::Failure::invalid_harness(message)
        }
        molten_evidence_proof_core::error::EvidenceError::Divergence(divergence) => {
            crate::error::Failure::harness_divergence(crate::error::HarnessDivergence::new(
                divergence.kind,
                divergence.step,
                divergence.expected,
                divergence.actual,
                divergence.detail,
            ))
        }
    }
}
