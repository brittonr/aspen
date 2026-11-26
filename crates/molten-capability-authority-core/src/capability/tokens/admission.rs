//! Capability admission diagnostics: proofset boundary checks and per-token checks.

use super::CapabilityProofset;
use super::CapabilityRequest;
use super::CapabilityToken;
use super::WILDCARD_SCOPE;
use crate::error::RefContext;
use crate::error::Result;

pub fn capability_taxonomy() -> &'static [&'static str] {
    &[
        "identity-ref",
        "transport-receipt",
        "peer-session",
        "handoff-bundle",
        "bootstrap-ticket",
        "read-token",
        "write-token",
        "promotion-token",
        "authority-token",
        "membership-evidence",
    ]
}

/// Checks that the request's holder, session, context, and resource are canonical references.
pub fn validate_request_refs(request: &CapabilityRequest) -> Result<()> {
    crate::error::require_refs(
        [
            request.holder_ref.as_str(),
            request.session_ref.as_str(),
            request.context_ref.as_str(),
            request.resource_ref.as_str(),
        ],
        RefContext::Bare,
    )
}

/// Proofset-level mismatches against the request: holder, session, context, then each required
/// policy and resource reference the proofset lacks.
pub fn proofset_boundary_diagnostics(proofset: &CapabilityProofset, request: &CapabilityRequest) -> Vec<String> {
    let mut diagnostics = Vec::new();
    push_mismatch(&mut diagnostics, "proofset holder", &proofset.holder_ref, &request.holder_ref);
    push_mismatch(&mut diagnostics, "proofset session", &proofset.session_ref, &request.session_ref);
    push_mismatch(&mut diagnostics, "proofset context", &proofset.context_ref, &request.context_ref);
    let missing_policies = missing(&request.required_policy_refs, &proofset.policy_refs)
        .map(|required| format!("missing policy ref {required}"));
    let missing_resources = missing(&request.required_resource_refs, &proofset.resource_refs)
        .map(|required| format!("missing resource ref {required}"));
    diagnostics.extend(missing_policies.chain(missing_resources));
    diagnostics
}

fn missing<'a>(required: &'a [String], available: &'a [String]) -> impl Iterator<Item = &'a String> {
    required.iter().filter(|reference| !available.contains(reference))
}

/// Every reason `token` does not admit `request` under `proofset`; empty when it admits it.
pub fn token_diagnostics(
    token: &CapabilityToken,
    proofset: &CapabilityProofset,
    request: &CapabilityRequest,
) -> Vec<String> {
    let mut diagnostics = binding_diagnostics(token, request);
    if token.scope != request.scope && token.scope != WILDCARD_SCOPE {
        diagnostics.push(format!("scope mismatch expected {} actual {}", request.scope, token.scope));
    }
    let is_wildcard_unattenuated = token.scope == WILDCARD_SCOPE && token.attenuation != "attenuated";
    let is_expired = request.at_tick > token.expires_at_tick;
    let is_issuer_revoked = proofset.revocation_refs.contains(&token.issuer_ref);
    let is_delegation_revoked =
        token.delegation_refs.iter().any(|reference| proofset.revocation_refs.contains(reference));
    let lifetime = [
        (is_wildcard_unattenuated, "over-broad scope lacks attenuation"),
        (is_expired, "capability token expired"),
        (is_issuer_revoked, "issuer revoked"),
        (is_delegation_revoked, "delegation revoked"),
    ];
    diagnostics.extend(lifetime.into_iter().filter(|(is_failed, _)| *is_failed).map(|(_, text)| String::from(text)));
    let unsatisfied = missing(&token.caveats, &request.caveat_context);
    diagnostics.extend(unsatisfied.map(|caveat| format!("caveat unsatisfied {caveat}")));
    diagnostics
}

/// Token kind (when the request names one), holder, session, context, resource, and ability.
fn binding_diagnostics(token: &CapabilityToken, request: &CapabilityRequest) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if let Some(required_kind) = request.required_token_kind.as_deref() {
        push_mismatch(&mut diagnostics, "token kind", &token.token_kind, required_kind);
    }
    push_mismatch(&mut diagnostics, "holder", &token.holder_ref, &request.holder_ref);
    push_mismatch(&mut diagnostics, "session", &token.session_ref, &request.session_ref);
    push_mismatch(&mut diagnostics, "context", &token.context_ref, &request.context_ref);
    push_mismatch(&mut diagnostics, "resource", &token.resource_ref, &request.resource_ref);
    push_mismatch(&mut diagnostics, "ability", &token.ability, &request.ability);
    diagnostics
}

fn push_mismatch(diagnostics: &mut Vec<String>, label: &str, actual: &str, expected: &str) {
    if actual != expected {
        diagnostics.push(format!("{label} mismatch expected {expected} actual {actual}"));
    }
}
