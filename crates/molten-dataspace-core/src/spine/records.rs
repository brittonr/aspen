//! Serializable spine records exchanged with the Nickel, Steel, Basalt and Valence adapters.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContractBackend {
    NickelStatic,
    SteelReviewed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ContractDecision {
    pub backend: ContractBackend,
    pub contract_id: String,
    pub contract_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BasaltRequest {
    pub contract_id: String,
    pub resource: String,
    pub ability: String,
    pub ucan_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct VerifiedBasaltGrant {
    pub grant_ref: String,
    pub verification_receipt_ref: String,
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub resource: String,
    pub ability: String,
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BasaltUcanAuthorityInput {
    pub contract_id: String,
    pub resource: String,
    pub ability: String,
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub request_ref: String,
    pub basalt_policy_ref: String,
    pub basalt_policy_source_ref: String,
    pub basalt_policy_export_ref: String,
    pub proofset_ref: String,
    pub ucan_verification_receipt_refs: Vec<String>,
    pub verified_grants: Vec<VerifiedBasaltGrant>,
    pub policy_allows: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct PolicyGateReceipt {
    pub envelope_ref: String,
    pub decision: String,
    pub predicate: String,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ValenceEvidenceRef {
    pub evidence_ref: String,
    pub claim: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct IntegrationEvidence {
    pub config_ref: String,
    pub local_route_ref: String,
    pub remote_bridge_ref: String,
    pub policy_ref: String,
}
