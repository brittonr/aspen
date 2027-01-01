//! Canonical claim subject selector, authority claim, and claim admission records, and the bounded
//! reference, caveat, and diagnostic validation they share.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

// r[impl molten.claim_authority.subject_selectors]
// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn subject_selector_value(selector: &SubjectSelector) -> Result<PackedValue> {
    validate_selector(selector)?;
    Ok(record("claim-subject-selector-v1", vec![
        string(CLAIM_SELECTOR_SCHEMA),
        text_field("selector-kind", &selector.selector_kind),
        text_field("selector-value", &selector.selector_value),
        text_field("subject-kind", &selector.subject_kind),
        ref_list("policy", &selector.policy_refs)?,
        ref_list("resource", &selector.resource_refs)?,
        text_list("caveats", &selector.caveats)?,
        checks_value(&selector_checks(selector)),
    ]))
}

// r[impl molten.claim_authority.claim_records]
pub fn value(claim: &Statement) -> Result<PackedValue> {
    validate(claim)?;
    Ok(record("authority-claim-v1", vec![
        string(AUTHORITY_CLAIM_SCHEMA),
        text_field("issuer", &claim.issuer_ref),
        text_field("holder", &claim.holder_ref),
        text_field("session", &claim.session_ref),
        text_field("context", &claim.context_ref),
        text_field("subject-selector", &claim.subject_selector_ref),
        ref_list("subjects", &claim.exact_subject_refs)?,
        text_field("claim-kind", &claim.claim_kind),
        text_field("claim-value", &claim.claim_value_ref),
        ref_list("evidence", &claim.evidence_refs)?,
        ref_list("policy", &claim.policy_refs)?,
        ref_list("resource", &claim.resource_refs)?,
        text_field("freshness", &claim.freshness_ref),
        ref_list("revocations", &claim.revocation_refs)?,
        text_list("caveats", &claim.caveats)?,
        checks_value(&[("evidence-only-until-admitted", "pass"), ("canonical-claim", "pass")]),
    ]))
}

/// The refs and checks of a claim admission receipt that do not come from the claim itself.
pub(super) struct AdmissionRecord<'a> {
    pub(super) decision: &'a str,
    pub(super) diagnostics: &'a [String],
    pub(super) selector_ref: &'a str,
    pub(super) claim_ref: &'a str,
}

pub(super) fn admission_value<V>(input: &AdmissionInput<V>, receipt: &AdmissionRecord<'_>) -> Result<PackedValue> {
    let capability_admission_refs = input
        .capability_admission
        .as_ref()
        .map(|admission| vec![admission.receipt_ref.clone()])
        .unwrap_or_default();
    Ok(record("authority-claim-admission-v1", vec![
        string(CLAIM_ADMISSION_SCHEMA),
        text_field("decision", receipt.decision),
        text_field("claim", receipt.claim_ref),
        text_field("subject-selector", receipt.selector_ref),
        text_field("holder", &input.claim.holder_ref),
        text_field("session", &input.claim.session_ref),
        text_field("context", &input.claim.context_ref),
        text_field("resource", receipt.selector_ref),
        text_field("ability", CLAIM_ATTEST_ABILITY),
        text_field("scope", &input.claim.claim_kind),
        ref_list("capability-admission", &capability_admission_refs)?,
        ref_list("ucan", &input.ucan_verification_refs)?,
        ref_list("basalt", &input.basalt_enforcement_refs)?,
        ref_list("policy", &input.local_policy_refs)?,
        ref_list("resource-evidence", &input.local_resource_refs)?,
        text_list("diagnostics", receipt.diagnostics)?,
        checks_value(&[
            (
                "capability-path-required",
                status(if input.capability_admission.is_some() {
                    CheckOutcome::Pass
                } else {
                    CheckOutcome::Fail
                }),
            ),
            (
                "ucan-proof-required",
                status(if !input.ucan_verification_refs.is_empty() {
                    CheckOutcome::Pass
                } else {
                    CheckOutcome::Fail
                }),
            ),
            (
                "basalt-proof-required",
                status(if !input.basalt_enforcement_refs.is_empty() {
                    CheckOutcome::Pass
                } else {
                    CheckOutcome::Fail
                }),
            ),
            ("peer-session-is-context-not-authority", "pass"),
            ("registry-readback-is-not-authority", "pass"),
            ("evidence-only", "pass"),
        ]),
    ]))
}

/// `<{label} [refs ...]>`, each a canonical reference, at most [`MAX_REFS`] of them.
pub(super) fn ref_list(label: &str, refs: &[String]) -> Result<PackedValue> {
    validate_refs(refs, "claim ref")?;
    Ok(strings_field(label, refs))
}

/// `<{label} [text ...]>`, at most [`MAX_DIAGNOSTICS`] of them.
pub(super) fn text_list(label: &str, values: &[String]) -> Result<PackedValue> {
    ensure_diagnostic_bound(values.len())?;
    Ok(strings_field(label, values))
}

pub(super) fn ensure_diagnostic_bound(count: usize) -> Result<()> {
    Ok(ensure_count_at_most(count, MAX_DIAGNOSTICS, "claim authority diagnostics")?)
}

fn validate_selector(selector: &SubjectSelector) -> Result<()> {
    match selector.selector_kind.as_str() {
        SELECTOR_EXACT_REF => validate_ref(&selector.selector_value, "exact claim subject ref")?,
        kind if BROAD_SELECTOR_KINDS.contains(&kind) => {
            validate_text("claim selector value", &selector.selector_value)?
        }
        other => {
            return Err(KernelError::Unsupported {
                vocabulary: Vocabulary::ClaimSelectorKind,
                value: String::from(other),
            });
        }
    }
    validate_text("claim selector subject kind", &selector.subject_kind)?;
    validate_refs(&selector.policy_refs, "claim selector policy ref")?;
    validate_refs(&selector.resource_refs, "claim selector resource ref")?;
    validate_caveats(&selector.caveats)
}

fn validate(claim: &Statement) -> Result<()> {
    validate_ref(&claim.issuer_ref, "claim issuer ref")?;
    validate_ref(&claim.holder_ref, "claim holder ref")?;
    validate_ref(&claim.session_ref, "claim session ref")?;
    validate_ref(&claim.context_ref, "claim context ref")?;
    validate_ref(&claim.subject_selector_ref, "claim selector ref")?;
    validate_refs(&claim.exact_subject_refs, "claim exact subject ref")?;
    validate_text("claim kind", &claim.claim_kind)?;
    validate_ref(&claim.claim_value_ref, "claim value ref")?;
    validate_refs(&claim.evidence_refs, "claim evidence ref")?;
    validate_refs(&claim.policy_refs, "claim policy ref")?;
    validate_refs(&claim.resource_refs, "claim resource ref")?;
    validate_ref(&claim.freshness_ref, "claim freshness ref")?;
    validate_refs(&claim.revocation_refs, "claim revocation ref")?;
    validate_caveats(&claim.caveats)
}

fn validate_caveats(caveats: &[String]) -> Result<()> {
    ensure_count_at_most(caveats.len(), MAX_CAVEATS, "claim caveats")?;
    caveats.iter().try_for_each(|caveat| validate_text("claim caveat", caveat))
}

/// At most [`MAX_REFS`] references, each canonical; the first failure is reported as `label`.
pub(super) fn validate_refs(refs: &[String], label: &'static str) -> Result<()> {
    ensure_count_at_most(refs.len(), MAX_REFS, label)?;
    check_refs(refs.iter().map(String::as_str), RefContext::Invalid(label))
}

pub(super) fn validate_ref(reference: &str, label: &'static str) -> Result<()> {
    check_ref(reference, RefContext::Invalid(label))
}

/// Denies a value that is empty or only whitespace.
pub(super) fn validate_text(label: &'static str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(KernelError::Empty { field: label });
    }
    Ok(())
}
