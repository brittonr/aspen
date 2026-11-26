//! Structural scans that keep mobile code, ambient authority, and inline payloads out of job
//! records.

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

fn traversal_refusal(error: molten_preserves_core::inspect::TraversalError) -> JobDagError {
    JobDagError::rejected(error.to_string())
}

/// The first ambient job token (`host-path`, `command`, ...) a record label or symbol names.
pub(crate) fn ambient_token(value: &PackedValue) -> Result<Option<String>> {
    molten_preserves_core::inspect::catalog::find_ambient_job_token(value)
        .map(|found| found.map(|found| found.token))
        .map_err(traversal_refusal)
}

pub(crate) fn reject_mobile_closure_config(config: &PackedValue) -> Result<()> {
    match ambient_token(config)? {
        Some(token) => Err(JobDagError::rejected(format!("job stage config contains mobile/ambient token {token}"))),
        None => Ok(()),
    }
}

pub(crate) fn reject_worker_ambient_tokens(value: &PackedValue) -> Result<()> {
    match ambient_token(value)? {
        Some(token) => Err(JobDagError::rejected(format!("job worker request contains mobile/ambient token {token}"))),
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
pub(crate) fn reject_blob_ref_job_inline_tokens(value: &PackedValue) -> Result<()> {
    for token in INLINE_TOKENS {
        if contains_text(value, token)? {
            return Err(JobDagError::rejected(format!(
                "job ref submission must use content refs, found inline token {token}"
            )));
        }
    }
    Ok(())
}
