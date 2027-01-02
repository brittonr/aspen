//! Capability admission diagnostics: proofset boundary checks and per-token checks.

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn grant_taxonomy() -> &'static [&'static str] {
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
pub fn validate_request_refs(request: &GrantRequest) -> Result<()> {
    crate::denial::check_refs(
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
pub fn proofset_boundary_diagnostics(proofset: &GrantProofset, request: &GrantRequest) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    diagnostics.extend(
        [
            ("proofset holder", proofset.holder_ref.as_str(), request.holder_ref.as_str()),
            ("proofset session", proofset.session_ref.as_str(), request.session_ref.as_str()),
            ("proofset context", proofset.context_ref.as_str(), request.context_ref.as_str()),
        ]
        .into_iter()
        .filter_map(|(label, actual, expected)| {
            mismatch(BindingComparison {
                label,
                actual,
                expected,
            })
        }),
    );
    let missing_policies = missing(&request.required_policy_refs, &proofset.policy_refs)
        .map(|required| format!("missing policy ref {required}"));
    let missing_resources = missing(&request.required_resource_refs, &proofset.resource_refs)
        .map(|required| format!("missing resource ref {required}"));
    diagnostics.extend(missing_policies.chain(missing_resources));
    debug_assert!(!request.holder_ref.is_empty());
    debug_assert!(!proofset.holder_ref.is_empty());
    diagnostics
}

fn missing<'a>(required: &'a [String], available: &'a [String]) -> impl Iterator<Item = &'a String> {
    required.iter().filter(|reference| !available.contains(reference))
}

/// Every reason `token` does not admit `request` under `proofset`; empty when it admits it.
pub fn token_diagnostics(token: &GrantToken, proofset: &GrantProofset, request: &GrantRequest) -> Vec<String> {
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
    debug_assert!(!token.issuer_ref.is_empty());
    debug_assert_eq!(is_expired, request.at_tick > token.expires_at_tick);
    diagnostics
}

/// Token kind (when the request names one), holder, session, context, resource, and ability.
struct BindingComparison<'a> {
    label: &'a str,
    actual: &'a str,
    expected: &'a str,
}

fn binding_diagnostics(token: &GrantToken, request: &GrantRequest) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(6);
    if let Some(required_kind) = request.required_token_kind.as_deref() {
        diagnostics.extend(mismatch(BindingComparison {
            label: "token kind",
            actual: &token.token_kind,
            expected: required_kind,
        }));
    }
    diagnostics.extend(
        [
            ("holder", token.holder_ref.as_str(), request.holder_ref.as_str()),
            ("session", token.session_ref.as_str(), request.session_ref.as_str()),
            ("context", token.context_ref.as_str(), request.context_ref.as_str()),
            ("resource", token.resource_ref.as_str(), request.resource_ref.as_str()),
            ("ability", token.ability.as_str(), request.ability.as_str()),
        ]
        .into_iter()
        .filter_map(|(label, actual, expected)| {
            mismatch(BindingComparison {
                label,
                actual,
                expected,
            })
        }),
    );
    debug_assert!(diagnostics.len() <= 6);
    debug_assert!(!request.ability.is_empty());
    diagnostics
}

/// `{label} mismatch expected {expected} actual {actual}` when the two differ.
fn mismatch(cmp: BindingComparison<'_>) -> Option<String> {
    let BindingComparison {
        label,
        actual,
        expected,
    } = cmp;
    (actual != expected).then(|| format!("{label} mismatch expected {expected} actual {actual}"))
}
