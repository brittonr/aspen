//! The live remote clearance workflow: a request, response, and import exchanged over a live
//! transport whose control, publish, receive, and ingress receipts stay opaque references.

use molten_preserves_core::model::*;

use super::answer::*;
use super::ask::*;
use super::embed::*;
use super::intake::*;
use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

const NOTES_LABEL: &str = "retention live workflow diagnostics";

/// The exchanged artifacts and the transport receipts of a live workflow before encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteGcClearanceLiveWorkflowValueInput<'a> {
    pub request_value: &'a PackedValue,
    pub response_value: &'a PackedValue,
    pub import_value: &'a PackedValue,
    pub request_control_ref: &'a str,
    pub request_publish_ref: &'a str,
    pub request_receive_ref: &'a str,
    pub request_ingress_ref: &'a str,
    pub response_control_ref: &'a str,
    pub response_publish_ref: &'a str,
    pub response_receive_ref: &'a str,
    pub response_ingress_ref: &'a str,
    pub transport_diagnostics: &'a [String],
}

/// A decoded `retention-remote-gc-clearance-live-workflow-v1` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceLiveWorkflow {
    pub workflow_ref: String,
    pub decision: String,
    pub request_ref: String,
    pub response_ref: String,
    pub import_ref: String,
    pub clearance_ref: Option<String>,
    pub peer_ref: String,
    pub remote_ref: String,
    pub request_live_refs: Vec<String>,
    pub response_live_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

struct FlowParts {
    request: RemoteGcClearanceRequest,
    response_ref: String,
    response: Option<RemoteGcClearanceResponse>,
    import: RemoteGcClearanceImport,
    diagnostics: Vec<String>,
}

fn validate_remote_gc_clearance_live_workflow_value_input(
    input: &RemoteGcClearanceLiveWorkflowValueInput<'_>,
) -> crate::failure::Result<()> {
    require_ref(
        input.request_control_ref,
        molten_preserves_core::view::FieldLabel("retention live request control ref"),
    )?;
    require_ref(
        input.request_publish_ref,
        molten_preserves_core::view::FieldLabel("retention live request publish ref"),
    )?;
    require_ref(
        input.request_receive_ref,
        molten_preserves_core::view::FieldLabel("retention live request receive ref"),
    )?;
    require_ref(
        input.request_ingress_ref,
        molten_preserves_core::view::FieldLabel("retention live request ingress ref"),
    )?;
    require_ref(
        input.response_control_ref,
        molten_preserves_core::view::FieldLabel("retention live response control ref"),
    )?;
    require_ref(
        input.response_publish_ref,
        molten_preserves_core::view::FieldLabel("retention live response publish ref"),
    )?;
    require_ref(
        input.response_receive_ref,
        molten_preserves_core::view::FieldLabel("retention live response receive ref"),
    )?;
    require_ref(
        input.response_ingress_ref,
        molten_preserves_core::view::FieldLabel("retention live response ingress ref"),
    )?;
    ensure_diagnostic_count(input.transport_diagnostics, "retention live transport diagnostics")
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The canonical live workflow record; it passes only when the transport, the response, and the
/// import raised no diagnostic.
pub fn remote_gc_clearance_live_workflow_value(
    input: &RemoteGcClearanceLiveWorkflowValueInput<'_>,
) -> crate::failure::Result<PackedValue> {
    validate_remote_gc_clearance_live_workflow_value_input(input)?;
    let parts = flow_parts(input)?;
    let request = &parts.request;
    let is_bound = parts.response.as_ref().is_some_and(|response| response.request_ref == request.request_ref);
    Ok(molten_preserves_core::build::record("retention-remote-gc-clearance-live-workflow-v1", vec![
        molten_preserves_core::build::string(
            molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_LIVE_WORKFLOW_SCHEMA,
        ),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), pass_or_deny(parts.diagnostics.is_empty())),
        embedded(molten_preserves_core::view::FieldLabel("request"), &request.request_ref, input.request_value),
        embedded(molten_preserves_core::view::FieldLabel("response"), &parts.response_ref, input.response_value),
        embedded(molten_preserves_core::view::FieldLabel("import"), &parts.import.import_ref, input.import_value),
        tagged_texts("request-live", &[
            input.request_control_ref.to_string(),
            input.request_publish_ref.to_string(),
            input.request_receive_ref.to_string(),
            input.request_ingress_ref.to_string(),
        ]),
        tagged_texts("response-live", &[
            input.response_control_ref.to_string(),
            input.response_publish_ref.to_string(),
            input.response_receive_ref.to_string(),
            input.response_ingress_ref.to_string(),
        ]),
        molten_preserves_core::build::record("scope", vec![
            tagged_text(molten_preserves_core::view::FieldLabel("requester"), &request.requester_ref),
            tagged_text(molten_preserves_core::view::FieldLabel("peer"), &request.peer_ref),
            tagged_text(molten_preserves_core::view::FieldLabel("remote"), &request.remote_ref),
            object_value(crate::codec::shapes::ObjectIdentity {
                object_ref: &request.object_ref,
                object_kind: &request.object_kind,
            }),
            tagged_text(molten_preserves_core::view::FieldLabel("class"), &request.retention_class),
            tagged_text(molten_preserves_core::view::FieldLabel("action"), &request.action),
        ]),
        tagged_texts("diagnostics", &parts.diagnostics),
        checks_value(&[
            ("request-response-bound", pass_or_deny(is_bound)),
            ("live-transport-bound", pass_or_deny(input.transport_diagnostics.is_empty())),
            ("import-gate", pass_or_deny(parts.import.decision == "pass")),
            ("transport-is-not-authority", "pass"),
            ("live-receipt-is-not-clearance", "pass"),
            ("authority-policy-still-required", "pass"),
            ("remote-gc-still-required", "pass"),
        ]),
    ]))
}

/// `<label "blake3:..." value>`.
fn embedded(label: molten_preserves_core::view::FieldLabel<'_>, reference: &str, value: &PackedValue) -> PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![
        molten_preserves_core::build::string(reference),
        value.clone(),
    ])
}

fn flow_parts(input: &RemoteGcClearanceLiveWorkflowValueInput<'_>) -> crate::failure::Result<FlowParts> {
    let request = parse_remote_gc_clearance_request(input.request_value)?;
    let response_ref = molten_preserves_core::build::canonical_hash(input.response_value);
    let (response, parse_diagnostic) = match parse_remote_gc_clearance_response(input.response_value) {
        Ok(response) => (Some(response), None),
        Err(error) => (None, Some(format!("remote-clearance-live-tampered-response:{}", error.failure_text()))),
    };
    let import = parse_remote_gc_clearance_import(input.import_value)?;
    let mut diagnostics = Vec::new();
    extend_bounded(&mut diagnostics, input.transport_diagnostics.to_vec(), MAX_DIAGNOSTICS, NOTES_LABEL)?;
    if let Some(diagnostic) = parse_diagnostic {
        push_note(&mut diagnostics, diagnostic, NOTES_LABEL)?;
    }
    extend_bounded(&mut diagnostics, response_notes(&request, response.as_ref())?, MAX_DIAGNOSTICS, NOTES_LABEL)?;
    extend_bounded(&mut diagnostics, import_notes(&request, &response_ref, &import)?, MAX_DIAGNOSTICS, NOTES_LABEL)?;
    extend_bounded(&mut diagnostics, import.diagnostics.clone(), MAX_DIAGNOSTICS, NOTES_LABEL)?;
    Ok(FlowParts {
        request,
        response_ref,
        response,
        import,
        diagnostics,
    })
}

fn response_notes(
    request: &RemoteGcClearanceRequest,
    response: Option<&RemoteGcClearanceResponse>,
) -> crate::failure::Result<Vec<String>> {
    let mut notes = Vec::new();
    let Some(response) = response else {
        return Ok(notes);
    };
    if response.request_ref != request.request_ref {
        push_note(&mut notes, "remote-clearance-live-wrong-request", NOTES_LABEL)?;
    }
    if response.decision != "pass" {
        push_note(&mut notes, "remote-clearance-live-response-not-pass", NOTES_LABEL)?;
    }
    Ok(notes)
}

fn import_notes(
    request: &RemoteGcClearanceRequest,
    response_ref: &str,
    import: &RemoteGcClearanceImport,
) -> crate::failure::Result<Vec<String>> {
    let mut notes = Vec::new();
    if import.request_ref != request.request_ref {
        push_note(&mut notes, "remote-clearance-live-import-wrong-request", NOTES_LABEL)?;
    }
    if import.response_ref != response_ref {
        push_note(&mut notes, "remote-clearance-live-import-wrong-response", NOTES_LABEL)?;
    }
    if import.peer_ref != request.peer_ref {
        push_note(&mut notes, "remote-clearance-live-import-wrong-peer", NOTES_LABEL)?;
    }
    if import.remote_ref != request.remote_ref {
        push_note(&mut notes, "remote-clearance-live-import-wrong-remote", NOTES_LABEL)?;
    }
    if import.decision != "pass" {
        push_note(&mut notes, "remote-clearance-live-import-deny", NOTES_LABEL)?;
    }
    Ok(notes)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Decodes a live workflow record; a passing workflow must bind its response and import to its
/// request.
pub fn parse_remote_gc_clearance_live_workflow(
    value: &PackedValue,
) -> crate::failure::Result<RemoteGcClearanceLiveWorkflow> {
    let fields = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-remote-gc-clearance-live-workflow-v1"),
        10,
        "expected <retention-remote-gc-clearance-live-workflow-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_LIVE_WORKFLOW_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention remote clearance live workflow schema"),
    )?;
    let checks = parse_checks(&fields[9])?;
    require_check(
        &checks,
        "transport-is-not-authority",
        molten_preserves_core::view::FieldLabel("retention remote clearance live workflow"),
    )?;
    require_check(
        &checks,
        "live-receipt-is-not-clearance",
        molten_preserves_core::view::FieldLabel("retention remote clearance live workflow"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision)?;
    let request = parse_embedded_remote_clearance_request(&fields[2])?;
    let (response_ref, response_value) = embedded_value(&fields[3], "response")?;
    let import = parse_embedded_remote_clearance_import(&fields[4])?;
    let request_live_refs = record_ref_sequence(&fields[5], "request-live")?;
    let response_live_refs = record_ref_sequence(&fields[6], "response-live")?;
    let diagnostics = record_string_sequence(&fields[8], "diagnostics")?;
    let is_pass = decision == "pass";
    if let Ok(response) = parse_remote_gc_clearance_response(response_value)
        && is_pass
        && response.request_ref != request.request_ref
    {
        return Err(crate::failure::KernelError::invalid_harness(
            "retention remote clearance live workflow pass response request mismatch",
        ));
    }
    if is_pass && (import.request_ref != request.request_ref || import.response_ref != response_ref) {
        return Err(crate::failure::KernelError::invalid_harness(
            "retention remote clearance live workflow pass import binding mismatch",
        ));
    }
    Ok(RemoteGcClearanceLiveWorkflow {
        workflow_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        request_ref: request.request_ref,
        response_ref,
        import_ref: import.import_ref,
        clearance_ref: import.clearance_ref,
        peer_ref: request.peer_ref,
        remote_ref: request.remote_ref,
        request_live_refs,
        response_live_refs,
        diagnostics,
        value: value.clone(),
    })
}
