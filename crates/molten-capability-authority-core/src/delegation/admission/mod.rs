//! Authority grant currentness, context admission, capability-scope admission, replay checks,
//! gatekeeper live refs, and revocation cleanup.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod liveness;

pub use liveness::cleanup_for_revocation;
pub use liveness::gatekeeper_resolve_live_ref;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::*;
use crate::denial::*;

const AUTHORITY_CURRENTNESS_DIAGNOSTIC_CAPACITY: usize = 8;

/// The request facts every admission path checks a context's capabilities, validity window, and
/// revocations against.
struct ScopeCheck<'a, V> {
    context: &'a Context<V>,
    requested_capability: &'a str,
    requested_operation: &'a str,
    requested_scope: &'a str,
    logical_time: u64,
    revocations: &'a [Revocation<V>],
}

struct DecisionReceiptInput<'a> {
    operation: &'a str,
    decision: String,
    context_ref: &'a str,
    capability: &'a str,
    scope: &'a str,
    logical_time: u64,
    diagnostics: &'a [String],
}

// r[impl molten.authority.independent_currentness_and_revocation_bounds]
// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn grant_currentness<V>(input: GrantCurrentnessInput<'_, V>) -> Result<GrantCurrentness> {
    validate_non_empty(input.requested_principal_ref, crate::wire::FieldLabel("authority requested principal ref"))?;
    validate_non_empty(input.requested_capability, crate::wire::FieldLabel("authority requested capability"))?;
    validate_non_empty(input.requested_operation, crate::wire::FieldLabel("authority requested operation"))?;
    validate_non_empty(input.requested_scope, crate::wire::FieldLabel("authority requested scope"))?;
    let context_refs = admit_context_refs(input.context)?;
    let request_refs = admit_currentness_request(CurrentnessRequestRefs {
        requested_principal_ref: input.requested_principal_ref,
        requested_operation: input.requested_operation,
        current_key_refs: input.current_key_refs,
    })?;
    let mut diagnostics = Vec::with_capacity(AUTHORITY_CURRENTNESS_DIAGNOSTIC_CAPACITY);
    let is_key_stale = context_refs.keys.iter().any(|key| !request_refs.current_keys.contains(key));
    // A context must name its signing keys, and every one of them must be current: one current key
    // never vouches for a stale sibling.
    let findings = [
        (context_refs.subject != request_refs.principal, "principal-mismatch"),
        (input.grant_epoch < input.minimum_epoch, "stale-epoch"),
        (input.grant_epoch > input.current_epoch, "not-yet-current-epoch"),
        (context_refs.keys.is_empty(), "no-signing-keys"),
        (!context_refs.keys.is_empty() && is_key_stale, "key-not-current"),
    ];
    diagnostics.extend(failed_findings(findings));
    diagnostics.extend(scope_diagnostics(&ScopeCheck {
        context: input.context,
        requested_capability: input.requested_capability,
        requested_operation: input.requested_operation,
        requested_scope: input.requested_scope,
        logical_time: input.logical_time,
        revocations: input.revocations,
    }));
    let decision = String::from(pass_or_fail(diagnostics.is_empty()));
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!input.requested_principal_ref.is_empty());
    Ok(GrantCurrentness { decision, diagnostics })
}

/// Admits a context against caller-supplied, context-independent facts: the expected principal,
/// minimum grant epoch and current key set never come from the context being judged.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn admit_context(input: ContextAdmissionInput<'_>) -> Result<Admission> {
    let context = parse_context(input.context_value)?;
    let revocations = parse_revocations(input.revocation_values)?;
    let currentness = grant_currentness(GrantCurrentnessInput {
        context: &context,
        requested_principal_ref: input.expected_principal_ref,
        requested_capability: input.requested_capability,
        requested_operation: input.requested_capability,
        requested_scope: input.requested_scope,
        logical_time: input.logical_time,
        grant_epoch: context.not_before.unwrap_or(AUTHORITY_DEFAULT_GRANT_EPOCH),
        minimum_epoch: input.minimum_epoch,
        current_epoch: input.logical_time,
        current_key_refs: input.current_key_refs,
        revocations: &revocations,
    })?;
    debug_assert!(!context.context_ref.is_empty());
    debug_assert!(!currentness.decision.is_empty());
    Ok(receipted_decision(DecisionReceiptInput {
        operation: "admission",
        decision: currentness.decision,
        context_ref: &context.context_ref,
        capability: input.requested_capability,
        scope: input.requested_scope,
        logical_time: input.logical_time,
        diagnostics: &currentness.diagnostics,
    }))
}

/// Grant-scope admission for callers with no independent principal or key source (job DAG
/// admission). It checks capability, scope, attenuation, validity window and revocation only. Its
/// receipt always records `principal-and-key-currentness-not-claimed`, so a pass is never evidence
/// of caller identity or key currentness.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn admit_grant_scope(input: GrantScopeAdmissionInput<'_>) -> Result<Admission> {
    let GrantScopeAdmissionInput {
        context_value,
        requested_capability,
        requested_scope,
        logical_time,
        revocation_values,
    } = input;
    validate_non_empty(requested_capability, crate::wire::FieldLabel("authority requested capability"))?;
    validate_non_empty(requested_scope, crate::wire::FieldLabel("authority requested scope"))?;
    let context = parse_context(context_value)?;
    let revocations = parse_revocations(revocation_values)?;
    let mut diagnostics = Vec::with_capacity(AUTHORITY_CURRENTNESS_DIAGNOSTIC_CAPACITY);
    diagnostics.extend(scope_diagnostics(&ScopeCheck {
        context: &context,
        requested_capability,
        requested_operation: requested_capability,
        requested_scope,
        logical_time,
        revocations: &revocations,
    }));
    let decision = String::from(pass_or_fail(diagnostics.is_empty()));
    diagnostics.push(String::from(CAPABILITY_SCOPE_NON_CLAIM));
    debug_assert!(!context.context_ref.is_empty());
    debug_assert!(!diagnostics.is_empty());
    Ok(receipted_decision(DecisionReceiptInput {
        operation: "capability-scope-admission",
        decision,
        context_ref: &context.context_ref,
        capability: requested_capability,
        scope: requested_scope,
        logical_time,
        diagnostics: &diagnostics,
    }))
}

/// Checks that a recorded receipt binds the context it is replayed against.
pub fn replay_verify_receipt<V>(receipt: &Receipt<V>, context_value: &PackedValue) -> Result<()> {
    let context = parse_context(context_value)?;
    if receipt.context_ref.as_deref() != Some(context.context_ref.as_str()) {
        return Err(KernelError::Denied("replay authority receipt does not bind recorded context"));
    }
    Ok(())
}

/// Whether `revocation` is effective at `logical_time` and names the context, its subject, one of
/// its delegations or keys, or one of its capabilities.
pub fn revocation_hits_context<V, W>(revocation: &Revocation<V>, context: &Context<W>, logical_time: u64) -> bool {
    let target = revocation.target_ref.as_str();
    let is_named = target == context.context_ref
        || target == context.subject_ref
        || context.delegation_refs.iter().any(|delegation| delegation == target)
        || context.key_refs.iter().any(|key| key == target)
        || context.capabilities.iter().any(|capability| grant_ref(&context.subject_ref, capability) == target);
    revocation.effective_at <= logical_time && is_named
}

/// Grant, scope, validity-window and revocation diagnostics shared by every admission path,
/// in check order.
fn scope_diagnostics<V>(check: &ScopeCheck<'_, V>) -> impl Iterator<Item = String> {
    let is_capability_denied = !check.context.capabilities.iter().any(|capability| {
        grant_allows_current_action(capability, RequestedGrantAction {
            capability: check.requested_capability,
            operation: check.requested_operation,
            scope: check.requested_scope,
        })
    });
    let is_premature = check.context.not_before.is_some_and(|not_before| check.logical_time < not_before);
    let is_expired = check.context.expires_at.is_some_and(|expires_at| check.logical_time >= expires_at);
    let is_revoked = check
        .revocations
        .iter()
        .any(|revocation| revocation_hits_context(revocation, check.context, check.logical_time));
    debug_assert!(!check.requested_capability.is_empty());
    debug_assert!(!check.requested_scope.is_empty());
    failed_findings([
        (is_capability_denied, "capability-denied"),
        (is_premature, "not-yet-valid"),
        (is_expired, "expired"),
        (is_revoked, "revoked"),
    ])
}

fn pass_or_fail(is_passing: bool) -> &'static str {
    if is_passing { "pass" } else { "fail" }
}

fn receipted_decision(input: DecisionReceiptInput<'_>) -> Admission {
    let diagnostics = input.diagnostics.iter().map(String::as_str).collect::<Vec<_>>();
    let receipt_value = receipt_value(ReceiptValueInput {
        operation: input.operation,
        decision: &input.decision,
        context_ref: Some(input.context_ref),
        capability: input.capability,
        scope: input.scope,
        logical_time: input.logical_time,
        diagnostics: &diagnostics,
    });
    let receipt_ref = canonical_hash(&receipt_value);
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Admission {
        decision: input.decision.clone(),
        receipt: Receipt {
            receipt_ref,
            operation: String::from(input.operation),
            decision: input.decision,
            context_ref: Some(String::from(input.context_ref)),
            value: receipt_value,
        },
    }
}
