//! Value helpers shared by the upgrade records: text and reference validation, bounded growth, the
//! `<none>`/`<some x>` encodings, and record readers that keep the upgrade module's denial texts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod labels;
pub(crate) mod numerals;
mod readers;

pub(crate) use labels::*;
pub(crate) use molten_preserves_core::build::*;
pub(crate) use molten_preserves_core::codec::*;
pub(crate) use molten_preserves_core::view::*;
pub(crate) use readers::*;

use crate::failure::*;

pub(crate) const REFS: molten_preserves_core::view::RefFormat =
    molten_preserves_core::view::RefFormat::CanonicalWithValue;

/// A non-empty canonical `blake3:` reference; the denial nests the shell's reference failure text.
pub fn validate_ref(value_ref: &str, field: &str) -> Result<()> {
    Ok(REFS.validate_ref(value_ref, FieldLabel(field))?)
}

pub(crate) fn require_non_empty_refs(refs: &[String], field: &str) -> Result<()> {
    if refs.is_empty() {
        return Err(KernelError::invalid_harness(format!("{field} cannot be empty")));
    }
    Ok(REFS.validate_refs(refs, field)?)
}

pub(crate) fn is_canonical_ref(value: &str) -> bool {
    molten_preserves_core::identity::validate_ref(value).is_ok()
}

pub(crate) fn pass_fail(is_pass: bool) -> &'static str {
    if is_pass { "pass" } else { "fail" }
}

/// Appends `value` unless the sink already holds `maximum` items.
pub(crate) fn push<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: u64,
    label: &str,
) -> Result<()> {
    Ok(molten_preserves_core::bounded::push(values, value, maximum, label)?)
}

pub(crate) fn ensure_count_at_most(count: usize, maximum: u64, label: &str) -> Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(count, maximum, label)?)
}

/// The sorted, deduplicated references.
pub(crate) fn sorted_refs(mut refs: Vec<String>) -> Vec<String> {
    refs.sort();
    refs.dedup();
    refs
}
