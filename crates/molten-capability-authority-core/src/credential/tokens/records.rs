//! Canonical capability token, proofset, and capability admission receipt records.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn capability_token_value(token: &CapabilityToken) -> Result<PackedValue> {
    let refs = [
        &token.issuer_ref,
        &token.holder_ref,
        &token.session_ref,
        &token.context_ref,
        &token.resource_ref,
    ];
    check_refs(refs.map(String::as_str), RefContext::Bare)?;
    Ok(record("capability-token-v1", vec![
        string(CAPABILITY_TOKEN_SCHEMA),
        text_field("token-kind", &token.token_kind),
        text_field("issuer-ref", &token.issuer_ref),
        text_field("holder-ref", &token.holder_ref),
        text_field("session-ref", &token.session_ref),
        text_field("context-ref", &token.context_ref),
        text_field("resource-ref", &token.resource_ref),
        text_field("ability", &token.ability),
        text_field("scope", &token.scope),
        text_field("attenuation", &token.attenuation),
        strings_field("caveats", &token.caveats),
        record("expires-at-tick", vec![u64_value(token.expires_at_tick)]),
        strings_field("revoked-refs", &token.revoked_refs),
        strings_field("policy-refs", &token.policy_refs),
        strings_field("resource-refs", &token.resource_refs),
        strings_field("delegation-refs", &token.delegation_refs),
        strings_field("evidence-refs", &token.evidence_refs),
    ]))
}

pub fn capability_proofset_value(proofset: &CapabilityProofset) -> Result<PackedValue> {
    let refs = [&proofset.holder_ref, &proofset.session_ref, &proofset.context_ref];
    check_refs(refs.map(String::as_str), RefContext::Bare)?;
    let token_values = proofset.tokens.iter().map(capability_token_value).collect::<Result<Vec<_>>>()?;
    Ok(record("capability-proofset-v1", vec![
        string(CAPABILITY_PROOFSET_SCHEMA),
        text_field("holder-ref", &proofset.holder_ref),
        text_field("session-ref", &proofset.session_ref),
        text_field("context-ref", &proofset.context_ref),
        record("tokens", vec![sequence(token_values)]),
        strings_field("policy-refs", &proofset.policy_refs),
        strings_field("resource-refs", &proofset.resource_refs),
        strings_field("revocation-refs", &proofset.revocation_refs),
        strings_field("evidence-refs", &proofset.evidence_refs),
    ]))
}

/// Admits `request` when the proofset matches its boundary and at least one token admits it; the
/// receipt lists every admitted token and every diagnostic, each token's prefixed by its ref.
pub fn admit_capability(
    proofset: &CapabilityProofset,
    request: &CapabilityRequest,
) -> Result<CapabilityAdmissionReceipt> {
    validate_request_refs(request)?;
    let mut diagnostics = proofset_boundary_diagnostics(proofset, request);
    let token_outcomes = proofset
        .tokens
        .iter()
        .map(|token| {
            let token_ref = canonical_hash(&capability_token_value(token)?);
            Ok((token_ref, token_diagnostics(token, proofset, request)))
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
    if admitted_token_refs.is_empty() {
        diagnostics.push(String::from("no admitted capability token for requested action"));
    }
    let is_admitted = diagnostics.is_empty();
    let decision = if is_admitted { DECISION_PASS } else { DECISION_DENY };
    let value = admission_value(decision, &diagnostics, &admitted_token_refs, request);
    Ok(CapabilityAdmissionReceipt {
        decision: String::from(decision),
        diagnostics,
        admitted_token_refs,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

/// An imported token is evidence only: it denies `operation` until capability admission passes.
pub fn imported_token_authority_denial(token_ref: &str, operation: &str) -> Result<CapabilityAdmissionReceipt> {
    check_ref(token_ref, RefContext::Bare)?;
    let diagnostics = vec![format!(
        "imported token {token_ref} is evidence-only until capability admission passes for {operation}"
    )];
    let value = record("capability-admission-receipt-v1", vec![
        string(CAPABILITY_ADMISSION_SCHEMA),
        text_field("decision", DECISION_DENY),
        strings_field("diagnostics", &diagnostics),
        strings_field("admitted-token-refs", &[]),
        text_field("operation", operation),
        text_field("evidence-only", "pass"),
    ]);
    Ok(CapabilityAdmissionReceipt {
        decision: String::from(DECISION_DENY),
        diagnostics,
        admitted_token_refs: Vec::new(),
        receipt_ref: canonical_hash(&value),
        value,
    })
}

fn admission_value(
    decision: &str,
    diagnostics: &[String],
    admitted_token_refs: &[String],
    request: &CapabilityRequest,
) -> PackedValue {
    record("capability-admission-receipt-v1", vec![
        string(CAPABILITY_ADMISSION_SCHEMA),
        text_field("decision", decision),
        text_field("holder-ref", &request.holder_ref),
        text_field("session-ref", &request.session_ref),
        text_field("resource-ref", &request.resource_ref),
        text_field("ability", &request.ability),
        text_field("scope", &request.scope),
        strings_field("admitted-token-refs", admitted_token_refs),
        strings_field("diagnostics", diagnostics),
        text_field("evidence-only", "capability-admission-does-not-grant-subsystem-trust"),
    ])
}
