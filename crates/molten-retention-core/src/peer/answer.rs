//! The peer's response to a clearance request: the request it answers and the clearance it issued.

use molten_preserves_core::model::*;

use super::ask::*;
use super::embed::*;
use super::slip::*;
use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

const NOTES_LABEL: &str = "retention remote clearance response diagnostics";

/// A decoded `retention-remote-gc-clearance-response-v1` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceResponse {
    pub response_ref: String,
    pub decision: String,
    pub request_ref: String,
    pub request: RemoteGcClearanceRequest,
    pub clearance_ref: String,
    pub clearance: RemoteGcClearance,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// What the peer observed about its copy when answering a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponseTerms<'a> {
    pub evidence_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub is_current: bool,
    pub revoked_refs: &'a [String],
    pub diagnostics: &'a [String],
}

fn remote_clearance_response_diagnostics(terms: &ResponseTerms<'_>) -> crate::failure::Result<Vec<String>> {
    validate_refs(terms.evidence_refs, "retention remote clearance response evidence ref")?;
    validate_refs(terms.retained_refs, "retention remote clearance response retained ref")?;
    validate_refs(terms.revoked_refs, "retention remote clearance response revoked ref")?;
    ensure_diagnostic_count(terms.diagnostics, NOTES_LABEL)?;
    let mut diagnostics = terms.diagnostics.to_vec();
    if !terms.is_current {
        push_note(&mut diagnostics, "remote-clearance-stale", NOTES_LABEL)?;
    }
    if !terms.revoked_refs.is_empty() {
        push_note(&mut diagnostics, "remote-clearance-revoked", NOTES_LABEL)?;
    }
    if !terms.retained_refs.is_empty() {
        push_note(&mut diagnostics, "remote-clearance-retained", NOTES_LABEL)?;
    }
    Ok(diagnostics)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The response the peer returns for the request in `request_value`; the clearance it embeds
/// passes only when the peer reported no stale, revoked, or retained copy and no diagnostic.
pub fn respond_to_request(
    request_value: &PackedValue,
    terms: &ResponseTerms<'_>,
) -> crate::failure::Result<RemoteGcClearanceResponse> {
    let request = parse_remote_gc_clearance_request(request_value)?;
    let diagnostics = remote_clearance_response_diagnostics(terms)?;
    let decision = pass_or_deny(diagnostics.is_empty());
    let mut clearance_evidence_refs = request.evidence_refs.clone();
    for reference in terms.evidence_refs {
        push_bounded(
            &mut clearance_evidence_refs,
            reference.clone(),
            MAX_REFS,
            "retention remote clearance response evidence refs",
        )?;
    }
    let clearance_value = remote_gc_clearance_value(&RemoteGcClearanceInput {
        decision,
        requester_ref: &request.requester_ref,
        peer_ref: &request.peer_ref,
        object_ref: &request.object_ref,
        object_kind: &request.object_kind,
        retention_class: &request.retention_class,
        action: &request.action,
        remote_ref: &request.remote_ref,
        policy_ref: &request.policy_ref,
        authority_ref: &request.authority_ref,
        evidence_refs: &clearance_evidence_refs,
        retained_refs: terms.retained_refs,
        is_current: terms.is_current,
        revoked_refs: terms.revoked_refs,
        diagnostics: &diagnostics,
    })?;
    let clearance = parse_remote_gc_clearance(&clearance_value)?;
    let value = remote_gc_clearance_response_value(&request, &clearance, decision, &diagnostics)?;
    debug_assert_eq!(clearance.decision, decision);
    debug_assert!(decision == "pass" || !diagnostics.is_empty());
    parse_remote_gc_clearance_response(&value)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The canonical response record binding `request` to `clearance`.
pub fn remote_gc_clearance_response_value(
    request: &RemoteGcClearanceRequest,
    clearance: &RemoteGcClearance,
    decision: &str,
    diagnostics: &[String],
) -> crate::failure::Result<PackedValue> {
    validate_decision(decision)?;
    ensure_diagnostic_count(diagnostics, NOTES_LABEL)?;
    validate_remote_gc_clearance_workflow_scope(request, clearance)?;
    debug_assert_eq!(request.object_ref, clearance.object_ref);
    debug_assert_eq!(request.peer_ref, clearance.peer_ref);
    Ok(molten_preserves_core::build::record("retention-remote-gc-clearance-response-v1", vec![
        molten_preserves_core::build::string(
            molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_RESPONSE_SCHEMA,
        ),
        molten_preserves_core::build::record("request", vec![
            molten_preserves_core::build::string(&request.request_ref),
            request.value.clone(),
        ]),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), decision),
        molten_preserves_core::build::record("clearance", vec![
            molten_preserves_core::build::string(&clearance.clearance_ref),
            clearance.value.clone(),
        ]),
        tagged_texts("diagnostics", diagnostics),
        checks_value(&[
            ("request-ref-verified", "pass"),
            ("clearance-ref-verified", "pass"),
            ("clearance-scope-bound", pass_or_deny(decision == clearance.decision)),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Decodes a response and checks its embedded request and clearance, their references, the
/// decision binding, and the scope binding.
pub fn parse_remote_gc_clearance_response(value: &PackedValue) -> crate::failure::Result<RemoteGcClearanceResponse> {
    let fields = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-remote-gc-clearance-response-v1"),
        6,
        "expected <retention-remote-gc-clearance-response-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_RESPONSE_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention remote clearance response schema"),
    )?;
    let request = parse_embedded_remote_clearance_request(&fields[1])?;
    let decision = record_string(&fields[2], "decision")?;
    validate_decision(&decision)?;
    let clearance = parse_embedded_remote_clearance(&fields[3])?;
    let diagnostics = record_string_sequence(&fields[4], "diagnostics")?;
    let checks = parse_checks(&fields[5])?;
    require_check(
        &checks,
        "request-ref-verified",
        molten_preserves_core::view::FieldLabel("retention remote clearance response"),
    )?;
    require_check(
        &checks,
        "clearance-ref-verified",
        molten_preserves_core::view::FieldLabel("retention remote clearance response"),
    )?;
    if decision != clearance.decision {
        return Err(crate::failure::KernelError::invalid_harness(
            "remote clearance response decision does not match clearance",
        ));
    }
    validate_remote_gc_clearance_workflow_scope(&request, &clearance)?;
    debug_assert_eq!(decision, clearance.decision);
    debug_assert_eq!(request.object_ref, clearance.object_ref);
    Ok(RemoteGcClearanceResponse {
        response_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        request_ref: request.request_ref.clone(),
        request,
        clearance_ref: clearance.clearance_ref.clone(),
        clearance,
        diagnostics,
        value: value.clone(),
    })
}
