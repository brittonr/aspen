pub use molten_evidence_proof_core::origin::TRUST_STATE_POLICY_TRUSTED;
pub use molten_evidence_proof_core::origin::TRUST_STATE_REPRODUCIBLE_VERIFIED;
pub use molten_evidence_proof_core::origin::TRUST_STATE_REVIEWED;
pub use molten_evidence_proof_core::origin::TRUST_STATE_SANDBOX_ONLY;

pub type Record = molten_evidence_proof_core::origin::Record<preserves::IOValue>;
pub type Evaluation = molten_evidence_proof_core::origin::Evaluation<preserves::IOValue>;
pub type BuildRecord = molten_evidence_proof_core::origin::BuildRecord<preserves::IOValue>;
pub type BuildVerification = molten_evidence_proof_core::origin::BuildVerification<preserves::IOValue>;
pub type BuildVerificationReceipt = molten_evidence_proof_core::origin::BuildVerificationReceipt<preserves::IOValue>;
pub type EvaluationInput<'a> = molten_evidence_proof_core::origin::EvaluationInput<'a, preserves::IOValue>;
pub type BuildVerificationInput<'a> =
    molten_evidence_proof_core::origin::BuildVerificationInput<'a, preserves::IOValue>;
