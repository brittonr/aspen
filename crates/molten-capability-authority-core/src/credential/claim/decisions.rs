//! Claim admission, downstream claim use, peer claim diagnostics, and registry readback.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::records::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

/// Field index of `<scope "claim-kind">` in an `authority-claim-admission-v1` record.
const ADMISSION_SCOPE_FIELD: usize = 9;
const ADMISSION_FIELD_COUNT: u64 = 17;

// r[impl molten.claim_authority.capability_profile]
pub fn grant_request(input: RequestInput<'_>) -> Result<crate::credential::tokens::GrantRequest> {
    validate_ref(input.holder_ref, crate::wire::FieldLabel("claim holder ref"))?;
    validate_ref(input.session_ref, crate::wire::FieldLabel("claim session ref"))?;
    validate_ref(input.context_ref, crate::wire::FieldLabel("claim context ref"))?;
    validate_ref(input.selector_ref, crate::wire::FieldLabel("claim selector ref"))?;
    validate_text(crate::wire::FieldLabel("claim kind"), input.claim_kind)?;
    validate_refs(input.policy_refs, "claim policy ref")?;
    validate_refs(input.resource_refs, "claim resource ref")?;
    debug_assert!(!input.holder_ref.is_empty());
    debug_assert!(!input.claim_kind.is_empty());
    Ok(crate::credential::tokens::GrantRequest {
        holder_ref: String::from(input.holder_ref),
        session_ref: String::from(input.session_ref),
        context_ref: String::from(input.context_ref),
        resource_ref: String::from(input.selector_ref),
        ability: String::from(CLAIM_ATTEST_ABILITY),
        scope: String::from(input.claim_kind),
        at_tick: input.at_tick,
        required_policy_refs: input.policy_refs.to_vec(),
        required_resource_refs: input.resource_refs.to_vec(),
        required_token_kind: Some(String::from(CLAIM_TOKEN_KIND)),
        caveat_context: Vec::new(),
    })
}

// r[impl molten.claim_authority.claim_records]
// r[impl molten.claim_authority.no_parallel_trust]
// r[impl molten.claim_authority.peer_session_context]
// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn admit<V>(input: &AdmissionInput<V>) -> Result<Admission> {
    let selector_ref = canonical_hash(&subject_selector_value(&input.selector)?);
    let claim_ref = canonical_hash(&value(&input.claim)?);
    if input.claim.subject_selector_ref != selector_ref {
        return admission(input, (selector_ref, claim_ref), vec![String::from("claim-selector-ref-mismatch")]);
    }
    let mut diagnostics = super::findings::admission_diagnostics(input, &selector_ref)?;
    diagnostics.sort();
    diagnostics.dedup();
    ensure_diagnostic_bound(diagnostics.len())?;
    admission(input, (selector_ref, claim_ref), diagnostics)
}

// r[impl molten.claim_authority.downstream_consumption]
pub fn decide_use(input: &UseInput) -> Result<UseDecision> {
    validate_ref(&input.required_selector_ref, crate::wire::FieldLabel("claim use selector ref"))?;
    validate_ref(&input.subject_ref, crate::wire::FieldLabel("claim use subject ref"))?;
    validate_ref(&input.freshness_ref, crate::wire::FieldLabel("claim use freshness ref"))?;
    validate_text(crate::wire::FieldLabel("claim use required kind"), &input.required_claim_kind)?;
    validate_text(crate::wire::FieldLabel("claim use subsystem"), &input.subsystem)?;
    validate_refs(&input.policy_refs, "claim use policy ref")?;
    validate_refs(&input.resource_refs, "claim use resource ref")?;
    let mut diagnostics = super::findings::use_diagnostics(input);
    diagnostics.sort();
    diagnostics.dedup();
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = record("authority-claim-use-decision-v1", vec![
        string(CLAIM_USE_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), decision),
        text_field(crate::wire::RecordTag("claim-admission"), &input.admission.receipt_ref),
        text_field(crate::wire::RecordTag("selector"), &input.required_selector_ref),
        text_field(crate::wire::RecordTag("claim-kind"), &input.required_claim_kind),
        text_field(crate::wire::RecordTag("subject"), &input.subject_ref),
        text_field(crate::wire::RecordTag("subsystem"), &input.subsystem),
        ref_list("policy", &input.policy_refs)?,
        ref_list("resource", &input.resource_refs)?,
        text_field(crate::wire::RecordTag("freshness"), &input.freshness_ref),
        text_list("diagnostics", &diagnostics)?,
        text_list("caveats", &[String::from(EVIDENCE_ONLY_CAVEAT)])?,
    ]);
    let decision_ref = canonical_hash(&value);
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(!decision_ref.is_empty());
    Ok(UseDecision {
        decision: String::from(decision),
        diagnostics,
        decision_ref,
        value,
    })
}

// r[impl molten.claim_authority.peer_diagnostics]
// r[impl molten.claim_authority.peer_session_context]
pub fn peer_diagnostic<V>(input: &PeerDiagnosticInput<V>) -> Result<PeerDiagnostic> {
    validate_ref(&input.peer_ref, crate::wire::FieldLabel("peer claim diagnostic peer ref"))?;
    if let Some(bootstrap_ref) = input.bootstrap_ref.as_deref() {
        validate_ref(bootstrap_ref, crate::wire::FieldLabel("peer claim diagnostic bootstrap ref"))?;
    }
    if let Some(session_ref) = input.session_ref.as_deref() {
        validate_ref(session_ref, crate::wire::FieldLabel("peer claim diagnostic session ref"))?;
    }
    validate_refs(&input.transport_refs, "peer claim diagnostic transport ref")?;
    validate_ref(&input.selector_ref, crate::wire::FieldLabel("peer claim diagnostic selector ref"))?;
    validate_text(crate::wire::FieldLabel("peer claim diagnostic claim kind"), &input.claim_kind)?;
    let mut diagnostics = super::findings::peer_diagnostics(input);
    diagnostics.sort();
    diagnostics.dedup();
    let is_denied = diagnostics.iter().any(|diagnostic| diagnostic.contains("claim"));
    let decision = if is_denied { DECISION_DENY } else { DECISION_PASS };
    let value = record("peer-claim-authority-diagnostic-v1", vec![
        text_field(crate::wire::RecordTag("decision"), decision),
        text_field(crate::wire::RecordTag("peer"), &input.peer_ref),
        text_field(crate::wire::RecordTag("bootstrap"), input.bootstrap_ref.as_deref().unwrap_or("none")),
        text_field(crate::wire::RecordTag("session"), input.session_ref.as_deref().unwrap_or("none")),
        ref_list("transport", &input.transport_refs)?,
        text_field(crate::wire::RecordTag("claim-kind"), &input.claim_kind),
        text_field(crate::wire::RecordTag("selector"), &input.selector_ref),
        text_list("diagnostics", &diagnostics)?,
        text_list("caveats", &[String::from(EVIDENCE_ONLY_CAVEAT)])?,
    ]);
    let diagnostic_ref = canonical_hash(&value);
    debug_assert_eq!(decision == DECISION_DENY, is_denied);
    debug_assert!(!diagnostic_ref.is_empty());
    Ok(PeerDiagnostic {
        decision: String::from(decision),
        diagnostics,
        diagnostic_ref,
        value,
    })
}

/// What a registry readback of `value` may say about it: claim records found in a registry are
/// evidence candidates, never admitted authority. `None` for any other value.
// r[impl molten.claim_authority.registry_readback]
pub fn readback_summary(value: &PackedValue) -> Option<&'static str> {
    [
        ("claim-subject-selector-v1", 8, "claim subject selector (evidence candidate only)"),
        ("authority-claim-v1", 16, "authority claim (not admitted by discovery)"),
        ("authority-claim-admission-v1", 17, "authority claim admission (policy-selected use still required)"),
    ]
    .into_iter()
    .find(|(label, arity, _)| value.symbol_record_fields(label, *arity).is_some())
    .map(|(_, _, summary)| summary)
}

/// Whether `admission` is an `authority-claim-admission-v1` record whose `<scope ...>` field names
/// exactly `claim_kind`. Any other shape names no claim kind.
pub fn admission_names_kind(admission: &PackedValue, claim_kind: &str) -> bool {
    admission
        .symbol_record_fields("authority-claim-admission-v1", ADMISSION_FIELD_COUNT)
        .and_then(|fields| fields[ADMISSION_SCOPE_FIELD].symbol_record_fields("scope", 1))
        .and_then(|scope| scope[0].as_str())
        .is_some_and(|kind| kind == claim_kind)
}

/// The admission receipt for `input` with `diagnostics`: pass exactly when there are none. `refs`
/// are the selector and claim references.
fn admission<V>(input: &AdmissionInput<V>, refs: (String, String), diagnostics: Vec<String>) -> Result<Admission> {
    let (selector_ref, claim_ref) = refs;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = admission_value(input, &AdmissionRecord {
        decision,
        diagnostics: &diagnostics,
        selector_ref: &selector_ref,
        claim_ref: &claim_ref,
    })?;
    let receipt_ref = canonical_hash(&value);
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(Admission {
        decision: String::from(decision),
        diagnostics,
        claim_ref,
        selector_ref,
        receipt_ref,
        value,
    })
}
