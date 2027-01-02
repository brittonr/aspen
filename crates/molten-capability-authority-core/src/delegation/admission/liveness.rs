//! Gatekeeper live refs and revocation cleanup.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::delegation::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

// r[impl molten.authority.independent_currentness_and_revocation_bounds]
// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn gatekeeper_resolve_live_ref(input: ContextAdmissionInput<'_>) -> Result<LiveRef> {
    let admission = admit_context(input)?;
    if admission.decision != "pass" {
        return Err(KernelError::Denied("gatekeeper resolution denied by authority context"));
    }
    let context = parse_context(input.context_value)?;
    let expires_at = context.expires_at;
    let evidence_refs = vec![admission.receipt.receipt_ref];
    let value = record("authority-live-ref-v1", vec![
        string(AUTHORITY_LIVE_REF_SCHEMA),
        text_field(crate::wire::RecordTag("authority-context"), &context.context_ref),
        text_field(crate::wire::RecordTag("scope"), input.requested_scope),
        text_field(crate::wire::RecordTag("capability"), input.requested_capability),
        text_field(crate::wire::RecordTag("attenuation"), "scoped"),
        record("expires-at", vec![molten_preserves_core::codec::optional_u64_value(expires_at)]),
        strings_field("evidence", &evidence_refs),
        passing_checks(&["gatekeeper-resolution", "scoped-live-ref", "expiry-bound"]),
    ]);
    let live_ref = canonical_hash(&value);
    debug_assert_eq!(admission.decision, "pass");
    debug_assert!(!live_ref.is_empty());
    Ok(LiveRef {
        live_ref,
        context_ref: context.context_ref,
        scope: String::from(input.requested_scope),
        attenuation: String::from("scoped"),
        expires_at,
        evidence_refs,
        value,
    })
}

/// Removes assertions bound to the revoked authority object once the revocation is effective.
///
/// `bound_authority` returns the authority an assertion is bound to (see
/// [`super::bound_principal_ref`]), or `None` for an assertion bound to no authority. Only
/// `authority-context` and `live-ref` targets name the authority an assertion is bound to; other
/// target kinds never match by reference coincidence, and `bound_authority` is not consulted for
/// them or for a revocation that is not yet effective.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn cleanup_for_revocation<A: Clone>(
    assertions: &[A],
    revocation_value: &PackedValue,
    logical_time: u64,
    bound_authority: impl Fn(&A) -> Option<String>,
) -> Result<(Vec<A>, Receipt)> {
    let revocation = parse_revocation(revocation_value)?;
    let is_effective = revocation.effective_at <= logical_time;
    let is_assertion_bound_kind = matches!(revocation.target_kind.as_str(), "authority-context" | "live-ref");
    let should_sweep = is_effective && is_assertion_bound_kind;
    let remaining = assertions
        .iter()
        .filter(|assertion| {
            !should_sweep || bound_authority(assertion).is_none_or(|bound| bound != revocation.target_ref)
        })
        .cloned()
        .collect::<Vec<_>>();
    let removed = assertions.len().saturating_sub(remaining.len());
    let removed_diagnostic = format!("cleanup-removed:{removed}");
    let mut diagnostics = vec![removed_diagnostic.as_str()];
    if !is_effective {
        diagnostics.push("revocation-not-yet-effective");
    } else if !is_assertion_bound_kind {
        diagnostics.push("target-kind-not-assertion-bound");
    }
    let decision = if is_effective { "pass" } else { "fail" };
    let receipt_value = receipt_value(ReceiptValueInput {
        operation: "cleanup",
        decision,
        context_ref: Some(&revocation.target_ref),
        capability: "cleanup",
        scope: &revocation.target_kind,
        logical_time,
        diagnostics: &diagnostics,
    });
    let receipt_ref = canonical_hash(&receipt_value);
    debug_assert!(remaining.len() <= assertions.len());
    debug_assert!(!receipt_ref.is_empty());
    Ok((remaining, Receipt {
        receipt_ref,
        operation: String::from("cleanup"),
        decision: String::from(decision),
        context_ref: Some(revocation.target_ref),
        value: receipt_value,
    }))
}
