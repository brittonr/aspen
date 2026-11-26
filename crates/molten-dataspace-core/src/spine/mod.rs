//! Runtime spine records: contract selection, Basalt UCAN authority inputs, policy gates and
//! integration evidence.

pub mod records;

pub use records::BasaltRequest;
pub use records::BasaltUcanAuthorityInput;
pub use records::ContractBackend;
pub use records::ContractDecision;
pub use records::IntegrationEvidence;
pub use records::PolicyGateReceipt;
pub use records::ValenceEvidenceRef;
pub use records::VerifiedBasaltGrant;

fn content_ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(bytes).into_string()
}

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
mod tests {
    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn contract_selection_records_static_nickel_and_reviewed_steel() {
        let nickel = super::nickel_contract_decision("static-policy", b"{ allowed = true }");
        let steel = super::steel_contract_decision("dynamic-review", b"(lambda (x) x)");
        assert_eq!(nickel.backend, super::ContractBackend::NickelStatic);
        assert_eq!(steel.backend, super::ContractBackend::SteelReviewed);
        assert_ne!(nickel.contract_ref, steel.contract_ref);
        assert!(molten_preserves_core::identity::validate_ref(&nickel.contract_ref).is_ok());
    }

    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn integration_evidence_binds_each_artifact_by_content() {
        let evidence = super::integration_evidence(b"config", b"route", b"bridge", b"policy");
        let swapped = super::integration_evidence(b"route", b"config", b"bridge", b"policy");
        assert!(molten_preserves_core::identity::validate_ref(&evidence.config_ref).is_ok());
        assert_ne!(evidence.config_ref, evidence.policy_ref);
        assert_ne!(evidence, swapped);
    }
}
