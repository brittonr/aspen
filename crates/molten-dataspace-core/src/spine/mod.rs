//! Runtime spine records: contract selection, Basalt UCAN authority inputs, policy gates and
//! integration evidence.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod delegation;
pub(crate) mod gates;
pub(crate) mod records;

pub use delegation::*;
pub use gates::*;
use molten_preserves_core::build::*;
pub use records::*;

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
