//! The requester's import of a peer response: evidence only, keeping the clearance only when the
//! response is bound to the request, peer, and remote and reports a current, unretained copy.

use molten_preserves_core::model::*;

use super::answer::*;
use super::ask::*;
use super::slip::*;
use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

const NOTES_LABEL: &str = "retention remote clearance import diagnostics";

/// The fields of an import record before encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteGcClearanceImportValueInput<'a> {
    pub decision: &'a str,
    pub request_ref: &'a str,
    pub response_ref: &'a str,
    pub clearance_ref: Option<&'a str>,
    pub peer_ref: &'a str,
    pub remote_ref: &'a str,
    pub diagnostics: &'a [String],
}

/// A decoded `retention-remote-gc-clearance-import-v1` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceImport {
    pub import_ref: String,
    pub decision: String,
    pub request_ref: String,
    pub response_ref: String,
    pub clearance_ref: Option<String>,
    pub peer_ref: String,
    pub remote_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The request the requester sent, the response it received, and the peer and remote it expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportTerms<'a> {
    pub request_value: &'a PackedValue,
    pub response_value: &'a PackedValue,
    pub expected_peer_ref: Option<&'a str>,
    pub expected_remote_ref: Option<&'a str>,
}

/// What the shell persists for one import: the clearance (only when the import passed), then the
/// import record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClearanceImport {
    pub clearance: Option<RemoteGcClearance>,
    pub import: RemoteGcClearanceImport,
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Imports the response in `terms`; a response that does not decode yields a denied import whose
/// only diagnostic is `remote-clearance-tampered-response:<failure>`.
pub fn import_remote_gc_clearance_response(terms: &ImportTerms<'_>) -> crate::failure::Result<ClearanceImport> {
    require_optional_ref(terms.expected_peer_ref, "retention remote clearance import expected peer ref")?;
    require_optional_ref(terms.expected_remote_ref, "retention remote clearance import expected remote ref")?;
    let request = parse_remote_gc_clearance_request(terms.request_value)?;
    let response = match parse_remote_gc_clearance_response(terms.response_value) {
        Ok(response) => response,
        Err(error) => return tampered_import(&request, terms.response_value, &error),
    };
    let diagnostics = remote_clearance_import_diagnostics(&request, &response, terms)?;
    let is_pass = diagnostics.is_empty();
    let clearance = is_pass.then(|| response.clearance.clone());
    let value = remote_gc_clearance_import_value(&RemoteGcClearanceImportValueInput {
        decision: pass_or_deny(is_pass),
        request_ref: &request.request_ref,
        response_ref: &response.response_ref,
        clearance_ref: clearance.as_ref().map(|stored| stored.clearance_ref.as_str()),
        peer_ref: &request.peer_ref,
        remote_ref: &request.remote_ref,
        diagnostics: &diagnostics,
    })?;
    let import = parse_remote_gc_clearance_import(&value)?;
    debug_assert_eq!(clearance.is_some(), is_pass);
    debug_assert_eq!(import.request_ref, request.request_ref);
    Ok(ClearanceImport { clearance, import })
}

fn tampered_import(
    request: &RemoteGcClearanceRequest,
    response_value: &PackedValue,
    error: &crate::failure::KernelError,
) -> crate::failure::Result<ClearanceImport> {
    let diagnostics = vec![format!("remote-clearance-tampered-response:{}", error.failure_text())];
    let response_ref = molten_preserves_core::build::canonical_hash(response_value);
    let value = remote_gc_clearance_import_value(&RemoteGcClearanceImportValueInput {
        decision: "deny",
        request_ref: &request.request_ref,
        response_ref: &response_ref,
        clearance_ref: None,
        peer_ref: &request.peer_ref,
        remote_ref: &request.remote_ref,
        diagnostics: &diagnostics,
    })?;
    let import = parse_remote_gc_clearance_import(&value)?;
    Ok(ClearanceImport {
        clearance: None,
        import,
    })
}

fn remote_clearance_import_diagnostics(
    request: &RemoteGcClearanceRequest,
    response: &RemoteGcClearanceResponse,
    terms: &ImportTerms<'_>,
) -> crate::failure::Result<Vec<String>> {
    let clearance = &response.clearance;
    let checks = [
        (response.request_ref != request.request_ref, "remote-clearance-wrong-request"),
        (response.decision != "pass", "remote-clearance-response-not-pass"),
        (clearance.decision != "pass", "remote-clearance-not-pass"),
        (!clearance.is_current, "remote-clearance-stale"),
        (!clearance.revoked_refs.is_empty(), "remote-clearance-revoked"),
        (!clearance.retained_refs.is_empty(), "remote-clearance-retained"),
        (clearance.peer_ref != request.peer_ref, "remote-clearance-wrong-peer"),
        (clearance.remote_ref != request.remote_ref, "remote-clearance-wrong-remote"),
        (
            terms.expected_peer_ref.is_some_and(|expected| expected != request.peer_ref),
            "remote-clearance-expected-peer-mismatch",
        ),
        (
            terms.expected_remote_ref.is_some_and(|expected| expected != request.remote_ref),
            "remote-clearance-expected-remote-mismatch",
        ),
    ];
    let mut diagnostics = Vec::new();
    for (_, note) in checks.into_iter().filter(|(is_failed, _)| *is_failed) {
        push_note(&mut diagnostics, note, NOTES_LABEL)?;
    }
    for diagnostic in &response.diagnostics {
        push_note(&mut diagnostics, diagnostic.clone(), NOTES_LABEL)?;
    }
    debug_assert!(diagnostics.len() >= response.diagnostics.len());
    debug_assert!(clearance.is_current || !diagnostics.is_empty());
    Ok(diagnostics)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The canonical import record for a validated `input`.
pub fn remote_gc_clearance_import_value(
    input: &RemoteGcClearanceImportValueInput<'_>,
) -> crate::failure::Result<PackedValue> {
    validate_decision(input.decision)?;
    require_ref(
        input.request_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance import request ref"),
    )?;
    require_ref(
        input.response_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance import response ref"),
    )?;
    require_optional_ref(input.clearance_ref, "retention remote clearance import clearance ref")?;
    require_ref(
        input.peer_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance import peer ref"),
    )?;
    require_ref(
        input.remote_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance import remote ref"),
    )?;
    ensure_diagnostic_count(input.diagnostics, NOTES_LABEL)?;
    debug_assert!(!input.request_ref.is_empty());
    debug_assert!(!input.response_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-remote-gc-clearance-import-v1", vec![
        molten_preserves_core::build::string(
            molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_IMPORT_SCHEMA,
        ),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("request"), input.request_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("response"), input.response_ref),
        tagged_optional_ref("clearance", input.clearance_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("peer"), input.peer_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("remote"), input.remote_ref),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("evidence-only", "pass"),
            ("local-clearance-stored", pass_or_deny(input.clearance_ref.is_some())),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Decodes and checks an import record.
pub fn parse_remote_gc_clearance_import(value: &PackedValue) -> crate::failure::Result<RemoteGcClearanceImport> {
    let fields = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-remote-gc-clearance-import-v1"),
        9,
        "expected <retention-remote-gc-clearance-import-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_IMPORT_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention remote clearance import schema"),
    )?;
    require_check(
        &parse_checks(&fields[8])?,
        "evidence-only",
        molten_preserves_core::view::FieldLabel("retention remote clearance import"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision)?;
    let request_ref = record_ref(&fields[2], "request")?;
    let response_ref = record_ref(&fields[3], "response")?;
    let clearance_ref = record_optional_ref(&fields[4], "clearance")?;
    let peer_ref = record_ref(&fields[5], "peer")?;
    let remote_ref = record_ref(&fields[6], "remote")?;
    let diagnostics = record_string_sequence(&fields[7], "diagnostics")?;
    debug_assert!(!request_ref.is_empty());
    debug_assert!(!response_ref.is_empty());
    Ok(RemoteGcClearanceImport {
        import_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        request_ref,
        response_ref,
        clearance_ref,
        peer_ref,
        remote_ref,
        diagnostics,
        value: value.clone(),
    })
}
