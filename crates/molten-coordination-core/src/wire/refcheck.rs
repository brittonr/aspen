//! Field checks shared by coordination values: non-empty fields, canonical content refs, and
//! bounded reference lists.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
/// Field label for coordination field/reference validation diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldLabel<'a>(pub &'a str);

pub fn validate_non_empty(value: &str, label: FieldLabel<'_>) -> crate::denial::Result<()> {
    if value.is_empty() {
        return Err(crate::denial::ControlError::EmptyField {
            label: label.0.to_owned(),
        });
    }
    Ok(())
}

// r[impl molten.runtime_spine.canonical_content_refs.migration]
/// A non-empty canonical `blake3:` content ref.
pub fn validate_ref(value: &str, label: FieldLabel<'_>) -> crate::denial::Result<()> {
    validate_non_empty(value, label)?;
    molten_preserves_core::identity::validate_ref(value).map_err(|issue| crate::denial::ControlError::ContentRef {
        label: label.0.to_owned(),
        value: value.to_owned(),
        issue,
    })
}

/// At most [`MAX_COORDINATION_REFS`] canonical content refs.
pub fn validate_refs(values: &[String], label: &str) -> crate::denial::Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), crate::vocab::MAX_COORDINATION_REFS, label)?;
    values.iter().try_for_each(|value| validate_ref(value, FieldLabel(label)))
}

pub fn validate_optional_ref(value: Option<&str>, label: &str) -> crate::denial::Result<()> {
    value.map_or(Ok(()), |value| validate_ref(value, FieldLabel(label)))
}
