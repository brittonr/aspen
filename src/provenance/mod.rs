//! Artifact provenance admission.
//!
//! Records, build verification and trust admission live in `molten-evidence-proof-core`; this
//! shell keeps the `preserves::IOValue` signatures and value-carrying types its callers use.

pub use molten_evidence_proof_core::provenance::BuildParam;
pub use molten_evidence_proof_core::provenance::BuildRecordInput;
pub use molten_evidence_proof_core::provenance::BuildVerificationBinding;
pub use molten_evidence_proof_core::provenance::EvidenceOnlyBoundaryDecision;
pub use molten_evidence_proof_core::provenance::EvidenceOnlyBoundaryInput;
pub use molten_evidence_proof_core::provenance::ProvenanceProfileThreshold;
pub use molten_evidence_proof_core::provenance::RecordInput;
pub use molten_evidence_proof_core::provenance::TRUST_STATE_POLICY_TRUSTED;
pub use molten_evidence_proof_core::provenance::TRUST_STATE_REPRODUCIBLE_VERIFIED;
pub use molten_evidence_proof_core::provenance::TRUST_STATE_REVIEWED;
pub use molten_evidence_proof_core::provenance::TRUST_STATE_SANDBOX_ONLY;
pub use molten_evidence_proof_core::provenance::evaluate_build_verification_binding;
pub use molten_evidence_proof_core::provenance::operation_profile_threshold;

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

pub type Record = molten_evidence_proof_core::provenance::Record<IoValue>;
pub type Evaluation = molten_evidence_proof_core::provenance::Evaluation<IoValue>;
pub type BuildRecord = molten_evidence_proof_core::provenance::BuildRecord<IoValue>;
pub type BuildVerification = molten_evidence_proof_core::provenance::BuildVerification<IoValue>;
pub type BuildVerificationReceipt = molten_evidence_proof_core::provenance::BuildVerificationReceipt<IoValue>;
pub type EvaluationInput<'a> = molten_evidence_proof_core::provenance::EvaluationInput<'a, IoValue>;
pub type BuildVerificationInput<'a> = molten_evidence_proof_core::provenance::BuildVerificationInput<'a, IoValue>;

fn unpack(value: molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::evidence::unpacked(&value)
}

fn kernel<T>(result: molten_evidence_proof_core::error::Result<T>) -> Result<T> {
    result.map_err(crate::evidence::evidence_failure)
}

pub fn record_value(input: &RecordInput<'_>) -> Result<IoValue> {
    unpack(kernel(molten_evidence_proof_core::provenance::record_value(input))?)
}

/// A reviewed record whose refs are derived from `artifact_ref` and this build's toolchain version.
pub fn synthetic_reviewed_record(artifact_ref: &str) -> Result<IoValue> {
    let value =
        molten_evidence_proof_core::provenance::synthetic_reviewed_record(artifact_ref, env!("CARGO_PKG_VERSION"));
    unpack(kernel(value)?)
}

pub fn build_record_value(input: &BuildRecordInput<'_>) -> Result<IoValue> {
    unpack(kernel(molten_evidence_proof_core::provenance::build_record_value(input))?)
}

pub fn verify_build(input: &BuildVerificationInput<'_>) -> Result<BuildVerification> {
    let build_record_value = crate::evidence::packed(input.build_record_value)?;
    let verification = molten_evidence_proof_core::provenance::verify_build(
        &molten_evidence_proof_core::provenance::BuildVerificationInput {
            build_record_value: &build_record_value,
            actual_artifact_ref: input.actual_artifact_ref,
            prior_diagnostics: input.prior_diagnostics,
        },
    );
    kernel(verification)?.try_map_value(unpack)
}

// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn evaluate(input: &EvaluationInput<'_>) -> Result<Evaluation> {
    let provenance_values = packed_all(input.provenance_values)?;
    let build_verification_values = packed_all(input.build_verification_values)?;
    let evaluation =
        molten_evidence_proof_core::provenance::evaluate(&molten_evidence_proof_core::provenance::EvaluationInput {
            operation: input.operation,
            profile: input.profile,
            artifact_ref: input.artifact_ref,
            provenance_values: &provenance_values,
            build_verification_values: &build_verification_values,
            prior_diagnostics: input.prior_diagnostics,
        });
    kernel(evaluation)?.try_map_value(unpack)
}

fn packed_all(values: &[IoValue]) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    values.iter().map(crate::evidence::packed).collect()
}

pub fn parse_record(value: &IoValue) -> Result<Record> {
    kernel(molten_evidence_proof_core::provenance::parse_record(&crate::evidence::packed(value)?))?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn parse_build_record(value: &IoValue) -> Result<BuildRecord> {
    kernel(molten_evidence_proof_core::provenance::parse_build_record(&crate::evidence::packed(value)?))?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn parse_build_verification_receipt(value: &IoValue) -> Result<BuildVerificationReceipt> {
    let value_packed = crate::evidence::packed(value)?;
    kernel(molten_evidence_proof_core::provenance::parse_build_verification_receipt(&value_packed))?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn summary(value: &IoValue) -> Result<String> {
    kernel(molten_evidence_proof_core::provenance::summary(&crate::evidence::packed(value)?))
}

pub fn evaluate_evidence_only_boundary(input: &EvidenceOnlyBoundaryInput<'_>) -> Result<EvidenceOnlyBoundaryDecision> {
    kernel(molten_evidence_proof_core::provenance::evaluate_evidence_only_boundary(input))
}

#[cfg(test)]
mod tests;
