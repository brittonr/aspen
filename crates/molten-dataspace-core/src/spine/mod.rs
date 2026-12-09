//! Runtime spine records: contract selection, Basalt UCAN authority inputs, policy gates and
//! integration evidence.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[doc(hidden)]
#[path = "basalt.rs"]
pub mod delegation;
pub mod gates;
pub mod records;

pub use delegation::BasaltUcanAuthorityReceipt;
pub use delegation::evaluate_basalt_request;
pub use delegation::evaluate_basalt_ucan_authority;
pub use gates::ReceiptIndex;
pub use gates::policy_gate_receipt;
pub use gates::valence_evidence_ref;
pub use gates::validate_cairn_receipt_ref;
use molten_preserves_core::build::*;
pub use records::BasaltRequest;
pub use records::BasaltUcanAuthorityInput;
pub use records::ContractBackend;
pub use records::ContractDecision;
pub use records::IntegrationEvidence;
pub use records::PolicyGateReceipt;
pub use records::ValenceEvidenceRef;
pub use records::VerifiedBasaltGrant;

/// The contract decision for a statically checked Nickel contract source.
pub fn nickel_contract_decision(contract_id: impl Into<String>, source: &[u8]) -> ContractDecision {
    ContractDecision {
        backend: ContractBackend::NickelStatic,
        contract_id: contract_id.into(),
        contract_ref: content_ref_from_bytes(source),
    }
}

/// The contract decision for a reviewed Steel script.
pub fn steel_contract_decision(contract_id: impl Into<String>, reviewed_script: &[u8]) -> ContractDecision {
    ContractDecision {
        backend: ContractBackend::SteelReviewed,
        contract_id: contract_id.into(),
        contract_ref: content_ref_from_bytes(reviewed_script),
    }
}

/// Content refs of the configuration, local route, remote bridge and policy artifacts.
pub fn integration_evidence(
    config: &[u8],
    local_route: &[u8],
    remote_bridge: &[u8],
    policy: &[u8],
) -> IntegrationEvidence {
    IntegrationEvidence {
        config_ref: content_ref_from_bytes(config),
        local_route_ref: content_ref_from_bytes(local_route),
        remote_bridge_ref: content_ref_from_bytes(remote_bridge),
        policy_ref: content_ref_from_bytes(policy),
    }
}

#[cfg(test)]
mod tests;
