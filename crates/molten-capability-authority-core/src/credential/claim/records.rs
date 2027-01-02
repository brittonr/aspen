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
        text_field(crate::wire::RecordTag("selector-kind"), &selector.selector_kind),
        text_field(crate::wire::RecordTag("selector-value"), &selector.selector_value),
        text_field(crate::wire::RecordTag("subject-kind"), &selector.subject_kind),
        ref_list("policy", &selector.policy_refs)?,
        ref_list("resource", &selector.resource_refs)?,
        text_list("caveats", &selector.caveats)?,
        checks_value(&selector_checks(selector)),
    ]))
}

// r[impl molten.claim_authority.claim_records]
pub fn value(claim: &Statement) -> Result<PackedValue> {
    validate(claim)?;
    debug_assert!(!claim.issuer_ref.is_empty());
    debug_assert!(!claim.claim_kind.is_empty());
    Ok(record("authority-claim-v1", vec![
        string(AUTHORITY_CLAIM_SCHEMA),
        text_field(crate::wire::RecordTag("issuer"), &claim.issuer_ref),
        text_field(crate::wire::RecordTag("holder"), &claim.holder_ref),
        text_field(crate::wire::RecordTag("session"), &claim.session_ref),
        text_field(crate::wire::RecordTag("context"), &claim.context_ref),
        text_field(crate::wire::RecordTag("subject-selector"), &claim.subject_selector_ref),
        ref_list("subjects", &claim.exact_subject_refs)?,
        text_field(crate::wire::RecordTag("claim-kind"), &claim.claim_kind),
        text_field(crate::wire::RecordTag("claim-value"), &claim.claim_value_ref),
        ref_list("evidence", &claim.evidence_refs)?,
        ref_list("policy", &claim.policy_refs)?,
        ref_list("resource", &claim.resource_refs)?,
        text_field(crate::wire::RecordTag("freshness"), &claim.freshness_ref),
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
    debug_assert!(!receipt.decision.is_empty());
    debug_assert!(!receipt.claim_ref.is_empty());
    Ok(record("authority-claim-admission-v1", vec![
        string(CLAIM_ADMISSION_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), receipt.decision),
        text_field(crate::wire::RecordTag("claim"), receipt.claim_ref),
        text_field(crate::wire::RecordTag("subject-selector"), receipt.selector_ref),
        text_field(crate::wire::RecordTag("holder"), &input.claim.holder_ref),
        text_field(crate::wire::RecordTag("session"), &input.claim.session_ref),
        text_field(crate::wire::RecordTag("context"), &input.claim.context_ref),
        text_field(crate::wire::RecordTag("resource"), receipt.selector_ref),
        text_field(crate::wire::RecordTag("ability"), CLAIM_ATTEST_ABILITY),
        text_field(crate::wire::RecordTag("scope"), &input.claim.claim_kind),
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
        SELECTOR_EXACT_REF => {
            validate_ref(&selector.selector_value, crate::wire::FieldLabel("exact claim subject ref"))?
        }
        kind if BROAD_SELECTOR_KINDS.contains(&kind) => {
            validate_text(crate::wire::FieldLabel("claim selector value"), &selector.selector_value)?
        }
        other => {
            return Err(KernelError::Unsupported {
                vocabulary: Vocabulary::ClaimSelectorKind,
                value: String::from(other),
            });
        }
    }
    validate_text(crate::wire::FieldLabel("claim selector subject kind"), &selector.subject_kind)?;
    validate_refs(&selector.policy_refs, "claim selector policy ref")?;
    validate_refs(&selector.resource_refs, "claim selector resource ref")?;
    debug_assert!(!selector.selector_value.is_empty());
    debug_assert!(!selector.subject_kind.is_empty());
    validate_caveats(&selector.caveats)
}

fn validate(claim: &Statement) -> Result<()> {
    validate_ref(&claim.issuer_ref, crate::wire::FieldLabel("claim issuer ref"))?;
    validate_ref(&claim.holder_ref, crate::wire::FieldLabel("claim holder ref"))?;
    validate_ref(&claim.session_ref, crate::wire::FieldLabel("claim session ref"))?;
    validate_ref(&claim.context_ref, crate::wire::FieldLabel("claim context ref"))?;
    validate_ref(&claim.subject_selector_ref, crate::wire::FieldLabel("claim selector ref"))?;
    validate_refs(&claim.exact_subject_refs, "claim exact subject ref")?;
    validate_text(crate::wire::FieldLabel("claim kind"), &claim.claim_kind)?;
    validate_ref(&claim.claim_value_ref, crate::wire::FieldLabel("claim value ref"))?;
    validate_refs(&claim.evidence_refs, "claim evidence ref")?;
    validate_refs(&claim.policy_refs, "claim policy ref")?;
    validate_refs(&claim.resource_refs, "claim resource ref")?;
    validate_ref(&claim.freshness_ref, crate::wire::FieldLabel("claim freshness ref"))?;
    validate_refs(&claim.revocation_refs, "claim revocation ref")?;
    validate_caveats(&claim.caveats)
}

fn validate_caveats(caveats: &[String]) -> Result<()> {
    ensure_count_at_most(caveats.len(), MAX_CAVEATS, "claim caveats")?;
    caveats.iter().try_for_each(|caveat| validate_text(crate::wire::FieldLabel("claim caveat"), caveat))
}

/// At most [`MAX_REFS`] references, each canonical; the first failure is reported as `label`.
pub(super) fn validate_refs(refs: &[String], label: &'static str) -> Result<()> {
    ensure_count_at_most(refs.len(), MAX_REFS, label)?;
    check_refs(refs.iter().map(String::as_str), RefContext::Invalid(label))
}

pub(super) fn validate_ref(reference: &str, label: crate::wire::FieldLabel) -> Result<()> {
    check_ref(reference, RefContext::Invalid(label.0))
}

/// Denies a value that is empty or only whitespace.
pub(super) fn validate_text(label: crate::wire::FieldLabel, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(KernelError::Empty { field: label.0 });
    }
    Ok(())
}
