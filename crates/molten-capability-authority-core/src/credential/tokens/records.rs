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
pub fn grant_token_value(token: &GrantToken) -> Result<PackedValue> {
    let refs = [
        &token.issuer_ref,
        &token.holder_ref,
        &token.session_ref,
        &token.context_ref,
        &token.resource_ref,
    ];
    check_refs(refs.map(String::as_str), RefContext::Bare)?;
    debug_assert_eq!(refs.len(), 5);
    debug_assert!(!token.issuer_ref.is_empty());
    Ok(record("capability-token-v1", vec![
        string(CAPABILITY_TOKEN_SCHEMA),
        text_field(crate::wire::RecordTag("token-kind"), &token.token_kind),
        text_field(crate::wire::RecordTag("issuer-ref"), &token.issuer_ref),
        text_field(crate::wire::RecordTag("holder-ref"), &token.holder_ref),
        text_field(crate::wire::RecordTag("session-ref"), &token.session_ref),
        text_field(crate::wire::RecordTag("context-ref"), &token.context_ref),
        text_field(crate::wire::RecordTag("resource-ref"), &token.resource_ref),
        text_field(crate::wire::RecordTag("ability"), &token.ability),
        text_field(crate::wire::RecordTag("scope"), &token.scope),
        text_field(crate::wire::RecordTag("attenuation"), &token.attenuation),
        strings_field("caveats", &token.caveats),
        record("expires-at-tick", vec![u64_value(token.expires_at_tick)]),
        strings_field("revoked-refs", &token.revoked_refs),
        strings_field("policy-refs", &token.policy_refs),
        strings_field("resource-refs", &token.resource_refs),
        strings_field("delegation-refs", &token.delegation_refs),
        strings_field("evidence-refs", &token.evidence_refs),
    ]))
}

pub fn grant_proofset_value(proofset: &GrantProofset) -> Result<PackedValue> {
    let refs = [&proofset.holder_ref, &proofset.session_ref, &proofset.context_ref];
    check_refs(refs.map(String::as_str), RefContext::Bare)?;
    let token_values = proofset.tokens.iter().map(grant_token_value).collect::<Result<Vec<_>>>()?;
    Ok(record("capability-proofset-v1", vec![
        string(CAPABILITY_PROOFSET_SCHEMA),
        text_field(crate::wire::RecordTag("holder-ref"), &proofset.holder_ref),
        text_field(crate::wire::RecordTag("session-ref"), &proofset.session_ref),
        text_field(crate::wire::RecordTag("context-ref"), &proofset.context_ref),
        record("tokens", vec![sequence(token_values)]),
        strings_field("policy-refs", &proofset.policy_refs),
        strings_field("resource-refs", &proofset.resource_refs),
        strings_field("revocation-refs", &proofset.revocation_refs),
        strings_field("evidence-refs", &proofset.evidence_refs),
    ]))
}

/// Admits `request` when the proofset matches its boundary and at least one token admits it; the
/// receipt lists every admitted token and every diagnostic, each token's prefixed by its ref.
pub fn admit_grant(proofset: &GrantProofset, request: &GrantRequest) -> Result<GrantAdmissionReceipt> {
    validate_request_refs(request)?;
    let mut diagnostics = proofset_boundary_diagnostics(proofset, request);
    let token_outcomes = proofset
        .tokens
        .iter()
        .map(|token| {
            let token_ref = canonical_hash(&grant_token_value(token)?);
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
    let receipt_ref = canonical_hash(&value);
    debug_assert_eq!(is_admitted, diagnostics.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(GrantAdmissionReceipt {
        decision: String::from(decision),
        diagnostics,
        admitted_token_refs,
        receipt_ref,
        value,
    })
}

/// Inputs for constructing an imported-token evidence-only denial receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportedTokenDenialInput<'a> {
    pub token_ref: &'a str,
    pub operation: &'a str,
}

/// An imported token is evidence only: it denies `operation` until capability admission passes.
pub fn imported_token_denial(input: ImportedTokenDenialInput<'_>) -> Result<GrantAdmissionReceipt> {
    let ImportedTokenDenialInput { token_ref, operation } = input;
    check_ref(token_ref, RefContext::Bare)?;
    let diagnostics = vec![format!(
        "imported token {token_ref} is evidence-only until capability admission passes for {operation}"
    )];
    let value = record("capability-admission-receipt-v1", vec![
        string(CAPABILITY_ADMISSION_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), DECISION_DENY),
        strings_field("diagnostics", &diagnostics),
        strings_field("admitted-token-refs", &[]),
        text_field(crate::wire::RecordTag("operation"), operation),
        text_field(crate::wire::RecordTag("evidence-only"), "pass"),
    ]);
    let receipt_ref = canonical_hash(&value);
    debug_assert_eq!(diagnostics.len(), 1);
    debug_assert!(!receipt_ref.is_empty());
    Ok(GrantAdmissionReceipt {
        decision: String::from(DECISION_DENY),
        diagnostics,
        admitted_token_refs: Vec::new(),
        receipt_ref,
        value,
    })
}

fn admission_value(
    decision: &str,
    diagnostics: &[String],
    admitted_token_refs: &[String],
    request: &GrantRequest,
) -> PackedValue {
    record("capability-admission-receipt-v1", vec![
        string(CAPABILITY_ADMISSION_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), decision),
        text_field(crate::wire::RecordTag("holder-ref"), &request.holder_ref),
        text_field(crate::wire::RecordTag("session-ref"), &request.session_ref),
        text_field(crate::wire::RecordTag("resource-ref"), &request.resource_ref),
        text_field(crate::wire::RecordTag("ability"), &request.ability),
        text_field(crate::wire::RecordTag("scope"), &request.scope),
        strings_field("admitted-token-refs", admitted_token_refs),
        strings_field("diagnostics", diagnostics),
        text_field(crate::wire::RecordTag("evidence-only"), "capability-admission-does-not-grant-subsystem-trust"),
    ])
}
