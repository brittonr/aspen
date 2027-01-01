//! Structural scans that keep mobile code, ambient authority, and inline payloads out of job
//! records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type PackedValue = molten_preserves_core::model::PackedValue;
use crate::denial::*;

const INLINE_TOKENS: [&str; 3] = ["inline-bytes", "inline-executable", "inline-dataset"];

/// Every string and symbol, with no node or depth budget: the inline-payload scan must not refuse
/// a large but well-formed submission that the shell's text scan admitted.
const UNBOUNDED: molten_preserves_core::inspect::TraversalLimits = molten_preserves_core::inspect::TraversalLimits {
    max_nodes: u64::MAX,
    max_depth: u64::MAX,
};

const TEXT_TOKENS: molten_preserves_core::inspect::TokenScope = molten_preserves_core::inspect::TokenScope {
    record_labels: true,
    symbols: true,
    strings: true,
    byte_strings: false,
    content_refs: false,
};

fn traversal_refusal(error: molten_preserves_core::inspect::TraversalError) -> WorkflowError {
    WorkflowError::rejected(error.to_string())
}

/// The first ambient job token (`host-path`, `command`, ...) a record label or symbol names, in
/// canonical packed byte order.
pub(crate) fn canonical_ambient_token(value: &PackedValue) -> Result<Option<String>> {
    molten_preserves_core::inspect::catalog::find_ambient_job_token(value)
        .map(|found| found.map(|found| found.token))
        .map_err(traversal_refusal)
}

/// Names the first ambient job token of a value in Preserves value order, the order in which the
/// shell's `IOValue` walk visits set elements and dictionary entries. A refusal names that token.
///
/// Packed sets and dictionaries iterate in canonical byte order, and `molten-preserves-core` has
/// no value-order comparator, so the shell answers. The kernel asks only when its own walk finds a
/// token or exceeds a bound: a walk that finishes clean visits every node, so its answer holds in
/// any order.
pub trait AmbientTokenOrder {
    /// The first ambient token of `value` in value order, or the walk's refusal.
    fn first_ambient_token(&self, value: &PackedValue) -> Result<Option<String>>;
}

/// The first ambient job token of `value` in the value order `order` supplies.
pub(crate) fn ambient_token(value: &PackedValue, order: &impl AmbientTokenOrder) -> Result<Option<String>> {
    match canonical_ambient_token(value) {
        Ok(None) => Ok(None),
        Ok(Some(_)) | Err(_) => order.first_ambient_token(value),
    }
}

pub(crate) fn reject_mobile_closure_config(config: &PackedValue, order: &impl AmbientTokenOrder) -> Result<()> {
    match ambient_token(config, order)? {
        Some(token) => Err(WorkflowError::rejected(format!("job stage config contains mobile/ambient token {token}"))),
        None => Ok(()),
    }
}

pub(crate) fn reject_worker_ambient_tokens(value: &PackedValue, order: &impl AmbientTokenOrder) -> Result<()> {
    match ambient_token(value, order)? {
        Some(token) => {
            Err(WorkflowError::rejected(format!("job worker request contains mobile/ambient token {token}")))
        }
        None => Ok(()),
    }
}

fn contains_text(value: &PackedValue, token: &str) -> Result<bool> {
    molten_preserves_core::inspect::find_match(value, TEXT_TOKENS, UNBOUNDED, |_, text| text.contains(token))
        .map(|found| found.is_some())
        .map_err(traversal_refusal)
}

/// Refuse a submission whose strings, symbols, or record labels name an inline payload token.
// r[impl molten.blob_ref_jobs.no_inline_large_bytes]
pub(crate) fn reject_blob_ref_inline_tokens(value: &PackedValue) -> Result<()> {
    for token in INLINE_TOKENS {
        if contains_text(value, token)? {
            return Err(WorkflowError::rejected(format!(
                "job ref submission must use content refs, found inline token {token}"
            )));
        }
    }
    Ok(())
}
