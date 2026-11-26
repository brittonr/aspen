//! Capability tokens, proofsets, capability admission, and UCAN verification receipts.

mod admission;
mod ucan;

pub use admission::capability_taxonomy;
pub use admission::proofset_boundary_diagnostics;
pub use admission::token_diagnostics;
pub use admission::validate_request_refs;
use molten_preserves_core::model::PackedValue;
pub use ucan::UCAN_CHECKS;
pub use ucan::UcanCheckEvaluator;
pub use ucan::UcanCheckSpec;
pub use ucan::UcanVerificationChecks;
pub use ucan::UcanVerificationInput;
pub use ucan::UcanVerificationReceipt;
pub use ucan::ucan_verification_diagnostics;
pub use ucan::validate_ucan_verification_input;

pub const CAPABILITY_TOKEN_SCHEMA: &str = "molten.capability-token.v1";
pub const CAPABILITY_PROOFSET_SCHEMA: &str = "molten.capability-proofset.v1";
pub const CAPABILITY_ADMISSION_SCHEMA: &str = "molten.capability-admission-receipt.v1";
pub const UCAN_VERIFICATION_RECEIPT_SCHEMA: &str = "molten.capability.ucan-verification-receipt.v1";
pub const WILDCARD_SCOPE: &str = "*";
pub const CHECK_STATUS_PASS: &str = "pass";
pub const CHECK_STATUS_FAIL: &str = "fail";
pub const DECISION_PASS: &str = "pass";
pub const DECISION_DENY: &str = "deny";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityToken {
    pub token_kind: String,
    pub issuer_ref: String,
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub resource_ref: String,
    pub ability: String,
    pub scope: String,
    pub attenuation: String,
    pub caveats: Vec<String>,
    pub expires_at_tick: u64,
    pub revoked_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub delegation_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityProofset {
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub tokens: Vec<CapabilityToken>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityRequest {
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub resource_ref: String,
    pub ability: String,
    pub scope: String,
    pub at_tick: u64,
    pub required_policy_refs: Vec<String>,
    pub required_resource_refs: Vec<String>,
    pub required_token_kind: Option<String>,
    pub caveat_context: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityAdmissionReceipt<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub admitted_token_refs: Vec<String>,
    pub value: V,
    pub receipt_ref: String,
}

crate::carrier::value_carrier!(CapabilityAdmissionReceipt {
    decision,
    diagnostics,
    admitted_token_refs,
    receipt_ref,
});
