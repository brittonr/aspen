//! Artifact provenance: records, build records, build verification, and trust admission per
//! operation and profile.
//!
//! A content hash names an artifact; it is not trust. Admission requires a provenance record whose
//! trust state meets the operation's threshold, and sensitive operations additionally require a
//! passing build verification bound to that record. Provenance receipts are evidence only: they
//! never stand in for authority, policy, resource, transport, retention or execution gates.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
mod codec;
mod linkage;
mod model;
mod rules;

pub use admission::evaluate;
pub use admission::operation_profile_threshold;
pub use admission::verify_build;
pub use codec::decode::parse_build_record;
pub use codec::decode::parse_build_verification_receipt;
pub use codec::decode::parse_record;
pub use codec::decode::summary;
pub use codec::encode::build_record_value;
pub use codec::encode::record_value;
pub use codec::encode::synthetic_ref;
pub use codec::encode::synthetic_reviewed_record;
pub use linkage::evaluate_build_verification_binding;
pub use linkage::evaluate_evidence_only_boundary;
pub use model::BuildParam;
pub use model::BuildRecord;
pub use model::BuildRecordInput;
pub use model::BuildVerification;
pub use model::BuildVerificationBinding;
pub use model::BuildVerificationInput;
pub use model::BuildVerificationReceipt;
pub use model::Evaluation;
pub use model::EvaluationInput;
pub use model::EvidenceOnlyBoundaryDecision;
pub use model::EvidenceOnlyBoundaryInput;
pub use model::ProvenanceProfileThreshold;
pub use model::Record;
pub use model::RecordInput;

pub const TRUST_STATE_REVIEWED: &str = "reviewed";
pub const TRUST_STATE_REPRODUCIBLE_VERIFIED: &str = "reproducible-verified";
pub const TRUST_STATE_POLICY_TRUSTED: &str = "policy-trusted";
pub const TRUST_STATE_SANDBOX_ONLY: &str = "sandbox-only";
pub const TRUST_STATE_UNKNOWN: &str = "unknown";
pub const TRUST_STATE_SOURCE_KNOWN: &str = "source-known";
pub const TRUST_STATE_BUILDER_ATTESTED: &str = "builder-attested";
pub const TRUST_STATE_DENIED: &str = "denied";
pub const PROFILE_NODE_CONTROL: &str = "node-control";
pub const PROFILE_LOCAL_TEST: &str = "local-test";
pub const OPERATION_INSTALL_POLICY_ARTIFACT: &str = "install-policy-artifact";
pub const OPERATION_INSTALL_MIGRATION_RECIPE: &str = "install-migration-recipe";
pub const OPERATION_INSTALL_PRODUCTION_EXECUTABLE: &str = "install-production-executable";
pub const OPERATION_REMOTE_SYNC_EXECUTE: &str = "remote-sync-execute";
/// The most refs of one kind a provenance artifact or evaluation carries.
pub const MAX_PROVENANCE_REFS: usize = 64;
const MAX_BUILD_PARAMS: usize = 64;
const MAX_BUILD_PARAM_BYTES: usize = 256;

const _: () = assert!(MAX_PROVENANCE_REFS > 0);
const _: () = assert!(MAX_BUILD_PARAMS > 0);
const _: () = assert!(MAX_BUILD_PARAM_BYTES > 0);

#[cfg(test)]
mod tests;
