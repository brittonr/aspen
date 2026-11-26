type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

use molten_capability_authority_core::capability::tokens::CAPABILITY_ADMISSION_SCHEMA;
use molten_capability_authority_core::capability::tokens::CAPABILITY_PROOFSET_SCHEMA;
use molten_capability_authority_core::capability::tokens::CAPABILITY_TOKEN_SCHEMA;
use molten_capability_authority_core::capability::tokens::CHECK_STATUS_FAIL;
use molten_capability_authority_core::capability::tokens::CHECK_STATUS_PASS;
use molten_capability_authority_core::capability::tokens::DECISION_DENY;
use molten_capability_authority_core::capability::tokens::DECISION_PASS;
use molten_capability_authority_core::capability::tokens::UCAN_CHECKS;
use molten_capability_authority_core::capability::tokens::UCAN_VERIFICATION_RECEIPT_SCHEMA;
pub use molten_capability_authority_core::capability::tokens::CapabilityProofset;
pub use molten_capability_authority_core::capability::tokens::CapabilityRequest;
pub use molten_capability_authority_core::capability::tokens::CapabilityToken;
pub use molten_capability_authority_core::capability::tokens::UcanVerificationChecks;
pub use molten_capability_authority_core::capability::tokens::UcanVerificationInput;
pub use molten_capability_authority_core::capability::tokens::capability_taxonomy;

const MAX_UCAN_RECEIPT_REFS: u64 = 1024;

pub type CapabilityAdmissionReceipt =
    molten_capability_authority_core::capability::tokens::CapabilityAdmissionReceipt<preserves::IOValue>;
pub type UcanVerificationReceipt =
    molten_capability_authority_core::capability::tokens::UcanVerificationReceipt<preserves::IOValue>;

fn kernel<T>(result: molten_capability_authority_core::error::Result<T>) -> Result<T> {
    result.map_err(crate::delegation::authority_kernel_failure)
}

pub fn capability_token_value(token: &CapabilityToken) -> Result<IoValue> {
    validate_refs([
        token.issuer_ref.as_str(),
        token.holder_ref.as_str(),
        token.session_ref.as_str(),
        token.context_ref.as_str(),
        token.resource_ref.as_str(),
    ])?;
    Ok(crate::preserves_rail::record("capability-token-v1", vec![
        crate::preserves_rail::string(CAPABILITY_TOKEN_SCHEMA),
        field("token-kind", &token.token_kind),
        field("issuer-ref", &token.issuer_ref),
        field("holder-ref", &token.holder_ref),
        field("session-ref", &token.session_ref),
        field("context-ref", &token.context_ref),
        field("resource-ref", &token.resource_ref),
        field("ability", &token.ability),
        field("scope", &token.scope),
        field("attenuation", &token.attenuation),
        string_list_field("caveats", &token.caveats),
        crate::preserves_rail::record("expires-at-tick", vec![crate::preserves_rail::u64_value(token.expires_at_tick)]),
        string_list_field("revoked-refs", &token.revoked_refs),
        string_list_field("policy-refs", &token.policy_refs),
        string_list_field("resource-refs", &token.resource_refs),
        string_list_field("delegation-refs", &token.delegation_refs),
        string_list_field("evidence-refs", &token.evidence_refs),
    ]))
}

pub fn capability_proofset_value(proofset: &CapabilityProofset) -> Result<IoValue> {
    validate_refs([
        proofset.holder_ref.as_str(),
        proofset.session_ref.as_str(),
        proofset.context_ref.as_str(),
    ])?;
    let token_values = proofset.tokens.iter().map(capability_token_value).collect::<Result<Vec<_>>>()?;
    Ok(crate::preserves_rail::record("capability-proofset-v1", vec![
        crate::preserves_rail::string(CAPABILITY_PROOFSET_SCHEMA),
        field("holder-ref", &proofset.holder_ref),
        field("session-ref", &proofset.session_ref),
        field("context-ref", &proofset.context_ref),
        crate::preserves_rail::record("tokens", vec![crate::preserves_rail::sequence(token_values)]),
        string_list_field("policy-refs", &proofset.policy_refs),
        string_list_field("resource-refs", &proofset.resource_refs),
        string_list_field("revocation-refs", &proofset.revocation_refs),
        string_list_field("evidence-refs", &proofset.evidence_refs),
    ]))
}

pub fn admit_capability(
    proofset: &CapabilityProofset,
    request: &CapabilityRequest,
) -> Result<CapabilityAdmissionReceipt> {
    kernel(molten_capability_authority_core::capability::tokens::validate_request_refs(request))?;
    let mut diagnostics = molten_capability_authority_core::capability::tokens::proofset_boundary_diagnostics(
        proofset, request,
    );
    let token_outcomes = proofset
        .tokens
        .iter()
        .map(|token| {
            let token_ref = crate::preserves_rail::canonical_hash(&capability_token_value(token)?)?;
            let token_diagnostics =
                molten_capability_authority_core::capability::tokens::token_diagnostics(token, proofset, request);
            Ok((token_ref, token_diagnostics))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut admitted_token_refs = Vec::with_capacity(token_outcomes.len());
    diagnostics.reserve(token_outcomes.iter().map(|(_, token_diagnostics)| token_diagnostics.len()).sum());
    for (token_ref, token_diagnostics) in token_outcomes {
        if token_diagnostics.is_empty() {
            admitted_token_refs.push(token_ref);
        } else {
            diagnostics.extend(token_diagnostics.into_iter().map(|diagnostic| format!("{token_ref}: {diagnostic}")));
        }
    }
    let decision = if diagnostics.is_empty() && !admitted_token_refs.is_empty() {
        "pass"
    } else {
        if admitted_token_refs.is_empty() {
            diagnostics.push("no admitted capability token for requested action".to_string());
        }
        "deny"
    };
    let value = admission_value(decision, &diagnostics, &admitted_token_refs, request);
    let receipt_ref = crate::preserves_rail::canonical_hash(&value)?;
    Ok(CapabilityAdmissionReceipt {
        decision: decision.to_string(),
        diagnostics,
        admitted_token_refs,
        value,
        receipt_ref,
    })
}

pub fn ucan_verification_receipt(input: &UcanVerificationInput) -> Result<UcanVerificationReceipt> {
    kernel(molten_capability_authority_core::capability::tokens::validate_ucan_verification_input(input))?;
    let diagnostics = molten_capability_authority_core::capability::tokens::ucan_verification_diagnostics(input);
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = ucan_verification_receipt_value(input, decision, &diagnostics);
    let receipt_ref = crate::preserves_rail::canonical_hash(&value)?;
    Ok(UcanVerificationReceipt {
        decision: decision.to_string(),
        diagnostics,
        compact_token_ref: input.compact_token_ref.clone(),
        proofset_ref: input.proofset_ref.clone(),
        proof_refs: input.proof_refs.clone(),
        verification_key_refs: input.verification_key_refs.clone(),
        caveat_decision_refs: input.caveat_decision_refs.clone(),
        revocation_fact_refs: input.revocation_fact_refs.clone(),
        replay_fact_refs: input.replay_fact_refs.clone(),
        derived_grant_refs: input.derived_grant_refs.clone(),
        request_ref: input.request_ref.clone(),
        holder_ref: input.holder_ref.clone(),
        session_ref: input.session_ref.clone(),
        context_ref: input.context_ref.clone(),
        resource_ref: input.resource_ref.clone(),
        ability: input.ability.clone(),
        scope: input.scope.clone(),
        value,
        receipt_ref,
    })
}
