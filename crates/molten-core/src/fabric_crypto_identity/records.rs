use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpaqueKeyHandle {
    pub schema: String,
    pub handle_ref: String,
    pub profile_ref: String,
    pub purpose: KeyPurpose,
    pub generation: u64,
    pub public_key_ref: String,
    pub backend_class: KeyBackendClass,
    pub backend_ref: String,
    pub currentness: KeyCurrentness,
    pub currentness_evidence_ref: String,
    pub secret_material_exposed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyGenerationRequest {
    pub operation_id: String,
    pub profile_ref: String,
    pub purpose: KeyPurpose,
    pub backend_class: KeyBackendClass,
    pub backend_ref: String,
    pub entropy_profile_ref: String,
    pub generation: u64,
    pub policy_ref: String,
    pub permit_first_boot_generation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyGenerationPlan {
    pub request: KeyGenerationRequest,
    pub algorithm: CryptoAlgorithm,
    pub persist_restricted: bool,
    pub replace_existing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureDomain {
    pub schema: String,
    pub domain_id: String,
    pub domain_version: String,
    pub purpose: KeyPurpose,
    pub payload_schema: String,
    pub payload_ref: String,
    pub signer_public_ref: String,
    pub verifier_context_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignRequest {
    pub operation_id: String,
    pub profile_ref: String,
    pub handle: OpaqueKeyHandle,
    pub domain: SignatureDomain,
    pub current_generation: u64,
    pub current_handle_ref: String,
    pub policy_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignPlan {
    pub operation_id: String,
    pub handle_ref: String,
    pub profile_ref: String,
    pub algorithm: CryptoAlgorithm,
    pub purpose: KeyPurpose,
    pub generation: u64,
    pub domain: SignatureDomain,
    pub policy_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureMetadata {
    pub profile_ref: String,
    pub algorithm: CryptoAlgorithm,
    pub purpose: KeyPurpose,
    pub generation: u64,
    pub signer_public_ref: String,
    pub domain_ref: String,
    pub payload_ref: String,
    pub verifier_context_ref: String,
    pub signature_ref: String,
    pub signature_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationRequest {
    pub operation_id: String,
    pub profile_ref: String,
    pub expected_domain: SignatureDomain,
    pub observed: SignatureMetadata,
    pub cryptographic_verification_passed: bool,
    pub signer_currentness: KeyCurrentness,
    pub signer_generation: u64,
    pub policy_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum VerificationDecisionKind {
    Accept,
    Deny,
}

impl VerificationDecisionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationDecision {
    pub kind: VerificationDecisionKind,
    pub issues: Vec<CryptoIdentityIssue>,
    pub profile_ref: String,
    pub purpose: KeyPurpose,
    pub payload_ref: String,
    pub signature_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterDiagnosticInput {
    pub profile_ref: String,
    pub purpose: KeyPurpose,
    pub generation: Option<u64>,
    pub currentness: Option<KeyCurrentness>,
    pub permission_status: AdapterPermissionStatus,
    pub backend_class: KeyBackendClass,
    pub public_key_ref: Option<String>,
    /// Opaque handle reference of the resolved key; a content ref, never key material.
    pub handle_ref: Option<String>,
    pub receipt_refs: Vec<String>,
    pub backend_locator: Option<String>,
    pub raw_error: Option<String>,
    pub bearer_token: Option<String>,
    pub private_material_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactedAdapterStatus {
    pub profile_ref: String,
    pub purpose: KeyPurpose,
    pub generation: Option<u64>,
    pub currentness: Option<KeyCurrentness>,
    pub permission_status: AdapterPermissionStatus,
    pub backend_class: KeyBackendClass,
    pub public_key_ref: Option<String>,
    pub handle_ref: Option<String>,
    pub receipt_refs: Vec<String>,
    pub has_redacted_backend_locator: bool,
    pub has_redacted_error: bool,
    pub has_redacted_bearer_token: bool,
    pub denied_private_material: bool,
}
