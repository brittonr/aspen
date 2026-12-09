//! Value helpers shared by the upgrade records: text and reference validation, bounded growth, the
//! `<none>`/`<some x>` encodings, and record readers that keep the upgrade module's denial texts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod labels;
pub(crate) mod numerals;
mod readers;

pub(crate) use labels::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
pub(crate) use readers::*;

use crate::failure::*;

pub(crate) fn validate_non_empty(value: &str, field: &str) -> Result<()> {
    if value.is_empty() {
        Err(KernelError::invalid_harness(format!("{field} cannot be empty")))
    } else {
        Ok(())
    }
}

/// A non-empty canonical `blake3:` reference; the denial nests the shell's reference failure text.
pub fn validate_ref(value_ref: &str, field: &str) -> Result<()> {
    validate_non_empty(value_ref, field)?;
    molten_preserves_core::identity::validate_ref(value_ref).map_err(|error| {
        let nested = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;
        KernelError::invalid_harness(format!(
            "{field} must be a canonical content ref, got {value_ref}: {nested}{error}, got {value_ref}"
        ))
    })
}

pub(crate) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    refs.iter().try_for_each(|value_ref| validate_ref(value_ref, field))
}

pub(crate) fn validate_optional_ref(value_ref: Option<&str>, field: &str) -> Result<()> {
    value_ref.map_or(Ok(()), |value_ref| validate_ref(value_ref, field))
}

pub(crate) fn require_non_empty_refs(refs: &[String], field: &str) -> Result<()> {
    if refs.is_empty() {
        return Err(KernelError::invalid_harness(format!("{field} cannot be empty")));
    }
    validate_refs(refs, field)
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

pub(crate) fn optional_u64_value(value: Option<u64>) -> PackedValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![u64_value(value)]))
}

/// The sorted, deduplicated references.
pub(crate) fn sorted_refs(mut refs: Vec<String>) -> Vec<String> {
    refs.sort();
    refs.dedup();
    refs
}
