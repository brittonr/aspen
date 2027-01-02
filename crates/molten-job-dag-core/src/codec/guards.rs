//! Field checks for job identifiers, refs, and the closed vocabularies of job records.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) const REFS: molten_preserves_core::view::RefFormat = molten_preserves_core::view::RefFormat::CanonicalBlake3;

const STAGE_KINDS: &[&str] = &["source", "map", "filter", "reduce", "materialize"];
const STAGE_OPERATIONS: &[&str] = &[
    "source",
    "materialize",
    "identity",
    "wrap",
    "tag-record",
    "project-field",
    "keep-all",
    "drop-all",
    "equals",
    "match-record",
    "count",
    "sum-u64",
    "sum-integers",
    "concat-lists",
];
const PARTITIONINGS: &[&str] = &["single", "partitioned"];
const EDGE_MATERIALIZATIONS: &[&str] = &["stream", "typed-ref", "content-ref"];
const REQUEST_MATERIALIZATIONS: &[&str] = &["inline", "typed-storage", "chunk-manifest"];
const RECEIPT_OPERATIONS: &[&str] = &[
    "install",
    "run",
    "stage",
    "memo-hit",
    "memo-miss",
    "materialize",
    "deny",
];
const DECISIONS: &[&str] = &["pass", "deny"];
const WORKER_DECISIONS: &[&str] = &["pass", "deny", "non-replayable"];
const WORKER_STATES: &[&str] = &["received", "running", "completed", "denied", "non-replayable"];
const BLOB_STATES: &[&str] = &[
    "queued",
    "fetching",
    "running",
    "result-ready",
    "complete",
    "failed",
    "cancelled",
];

/// `pass` when `ok`, otherwise `fail`.
pub(crate) const fn status(ok: bool) -> &'static str {
    if ok { "pass" } else { "fail" }
}

pub(crate) fn validate_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    Ok(molten_preserves_core::codec::require_non_empty(value, field)?)
}

// r[impl molten.runtime_spine.canonical_content_refs.migration]
/// Refuse an empty or non-canonical `blake3:` content ref, naming `field`.
pub fn validate_ref(value_ref: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    Ok(REFS.validate_ref(value_ref, field)?)
}

pub(crate) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    Ok(REFS.validate_refs(refs, field)?)
}

/// Validate every present optional ref.
pub(crate) fn validate_optional_ref(value_ref: Option<&str>, field: &str) -> Result<()> {
    Ok(REFS.validate_optional_ref(value_ref, field)?)
}

fn is_node_id_character(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')
}

/// Refuse an empty node id or one outside ASCII alphanumerics, `-`, `_`, and `.`.
pub fn validate_node_id(id: &str) -> Result<()> {
    validate_non_empty(id, molten_preserves_core::view::FieldLabel("job node id"))?;
    if id.chars().all(is_node_id_character) {
        return Ok(());
    }
    Err(WorkflowError::rejected(format!("job node id {id} must use ascii alphanumeric, '-', '_' or '.'")))
}

pub(crate) fn validate_node_ids(ids: &[String]) -> Result<()> {
    ids.iter().try_for_each(|id| validate_node_id(id))
}

/// Require `value` to be one of `admitted`, refusing as `unsupported {subject} {value}`.
fn require_member(value: &str, admitted: &[&str], subject: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if admitted.contains(&value) {
        return Ok(());
    }
    Err(WorkflowError::rejected(format!("unsupported {} {value}", subject.as_str())))
}

pub(crate) fn validate_stage_kind(kind: &str) -> Result<()> {
    require_member(kind, STAGE_KINDS, molten_preserves_core::view::FieldLabel("job stage kind"))
}

/// Refuse a stage operation outside the bounded built-in set.
pub fn validate_stage_operation(operation: &str) -> Result<()> {
    require_member(operation, STAGE_OPERATIONS, molten_preserves_core::view::FieldLabel("job stage operation"))
}

pub(crate) fn validate_partitioning(partitioning: &str) -> Result<()> {
    require_member(partitioning, PARTITIONINGS, molten_preserves_core::view::FieldLabel("job edge partitioning"))
}

pub(crate) fn validate_materialization(materialization: &str) -> Result<()> {
    require_member(
        materialization,
        EDGE_MATERIALIZATIONS,
        molten_preserves_core::view::FieldLabel("job edge materialization"),
    )
}

/// Refuse an output materialization other than `inline`, `typed-storage`, or `chunk-manifest`.
pub fn validate_request_materialization(materialization: &str) -> Result<()> {
    require_member(
        materialization,
        REQUEST_MATERIALIZATIONS,
        molten_preserves_core::view::FieldLabel("job output materialization"),
    )
}

pub(crate) fn validate_receipt_operation(operation: &str) -> Result<()> {
    require_member(operation, RECEIPT_OPERATIONS, molten_preserves_core::view::FieldLabel("job receipt operation"))
}

pub(crate) fn validate_decision(decision: &str) -> Result<()> {
    require_member(decision, DECISIONS, molten_preserves_core::view::FieldLabel("job receipt decision"))
}

pub(crate) fn validate_worker_decision(decision: &str) -> Result<()> {
    require_member(decision, WORKER_DECISIONS, molten_preserves_core::view::FieldLabel("job worker decision"))
}

pub(crate) fn validate_worker_state(state: &str) -> Result<()> {
    require_member(state, WORKER_STATES, molten_preserves_core::view::FieldLabel("job worker state"))
}

pub(crate) fn validate_blob_ref_state(state: &str) -> Result<()> {
    require_member(state, BLOB_STATES, molten_preserves_core::view::FieldLabel("job ref status state"))
}

pub(crate) fn validate_output_mode(output_mode: &str) -> Result<()> {
    require_member(output_mode, &["chunk-manifest"], molten_preserves_core::view::FieldLabel("job ref output mode"))
}

pub(crate) fn validate_blob_ref_handler_profile(handler_profile: &str) -> Result<()> {
    require_member(
        handler_profile,
        &["local-echo-v1"],
        molten_preserves_core::view::FieldLabel("job ref handler profile"),
    )
}
