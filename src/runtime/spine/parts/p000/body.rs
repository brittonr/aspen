type IoValue = preserves::IOValue;

const BASALT_UCAN_AUTHORITY_RECEIPT_SCHEMA: &str = "molten.runtime.basalt-ucan-authority-receipt.v1";
const DECISION_PASS: &str = "pass";
const DECISION_DENY: &str = "deny";
const BASALT_AUTHORITY_COMPONENT: &str = "basalt-contract";
const MAX_SPINE_DIAGNOSTICS: usize = 256;

pub use molten_dataspace_core::spine::BasaltRequest;
pub use molten_dataspace_core::spine::BasaltUcanAuthorityInput;
pub use molten_dataspace_core::spine::ContractBackend;
pub use molten_dataspace_core::spine::ContractDecision;
pub use molten_dataspace_core::spine::IntegrationEvidence;
pub use molten_dataspace_core::spine::PolicyGateReceipt;
pub use molten_dataspace_core::spine::ValenceEvidenceRef;
pub use molten_dataspace_core::spine::VerifiedBasaltGrant;
pub use molten_dataspace_core::spine::integration_evidence;
pub use molten_dataspace_core::spine::nickel_contract_decision;
pub use molten_dataspace_core::spine::steel_contract_decision;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasaltUcanAuthorityReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub derived_grant_refs: Vec<String>,
    pub value: IoValue,
    pub receipt_ref: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceiptIndex {
    entries: std::collections::BTreeMap<String, String>,
}

pub fn evaluate_basalt_request(
    request: &BasaltRequest,
    expected_resource: &str,
    expected_ability: &str,
) -> std::result::Result<(), super::RuntimeBoundaryError> {
    crate::preserves_rail::validate_content_ref(&request.ucan_ref)
        .map_err(|error| super::RuntimeBoundaryError::invalid_input(BASALT_AUTHORITY_COMPONENT, error.to_string()))?;
    if request.resource != expected_resource || request.ability != expected_ability {
        return Err(super::RuntimeBoundaryError::denied_operation(
            BASALT_AUTHORITY_COMPONENT,
            format!("request does not match resource={expected_resource} ability={expected_ability}"),
        ));
    }
    Err(super::RuntimeBoundaryError::denied_operation(
        BASALT_AUTHORITY_COMPONENT,
        "bare ucan_ref is not current authority; verified grant refs and UCAN verification receipt refs are required",
    ))
}

pub fn evaluate_basalt_ucan_authority(
    input: &BasaltUcanAuthorityInput,
) -> std::result::Result<BasaltUcanAuthorityReceipt, super::RuntimeBoundaryError> {
    validate_basalt_ucan_input(input)?;
    let diagnostics = basalt_ucan_diagnostics(input)?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let derived_grant_refs = input.verified_grants.iter().map(|grant| grant.grant_ref.clone()).collect::<Vec<_>>();
    let value = basalt_ucan_receipt_value(input, decision, &diagnostics, &derived_grant_refs);
    let receipt_ref = crate::preserves_rail::canonical_hash(&value)
        .map_err(|error| super::RuntimeBoundaryError::invalid_input(BASALT_AUTHORITY_COMPONENT, error.to_string()))?;
    Ok(BasaltUcanAuthorityReceipt {
        decision: decision.to_string(),
        diagnostics,
        derived_grant_refs,
        value,
        receipt_ref,
    })
}

