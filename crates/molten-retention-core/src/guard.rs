//! Field, reference, and count guards every artifact obeys.

/// A non-empty text of at most [`crate::vocab::MAX_TEXT_LEN`] bytes.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn validate_name(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> crate::failure::Result<()> {
    let label = label.as_str();
    if value.is_empty() {
        return Err(crate::failure::KernelError::invalid_harness(format!("{label} cannot be empty")));
    }
    molten_preserves_core::bounded::ensure_count_at_most(value.len(), crate::vocab::MAX_TEXT_LEN, label)?;
    Ok(())
}

/// A non-empty canonical `blake3:` content reference.
pub fn require_ref(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> crate::failure::Result<()> {
    validate_name(value, label)?;
    molten_preserves_core::identity::validate_ref(value).map_err(|error| {
        molten_preserves_core::view::ViewError::ContentRef {
            field: label.as_str().to_string(),
            value: value.to_string(),
            error,
        }
    })?;
    Ok(())
}

/// An optional reference that is canonical when present.
pub fn require_optional_ref(value: Option<&str>, label: &str) -> crate::failure::Result<()> {
    match value {
        Some(reference) => require_ref(reference, molten_preserves_core::view::FieldLabel(label)),
        None => Ok(()),
    }
}

/// At most [`crate::vocab::MAX_REFS`] canonical references.
pub fn validate_refs(values: &[String], label: &str) -> crate::failure::Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), crate::vocab::MAX_REFS, label)?;
    for value in values {
        require_ref(value, molten_preserves_core::view::FieldLabel(label))?;
    }
    Ok(())
}

/// At most [`crate::vocab::MAX_DIAGNOSTICS`] non-empty diagnostics.
pub fn validate_diagnostics(values: &[String], label: &str) -> crate::failure::Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), crate::vocab::MAX_DIAGNOSTICS, label)?;
    for value in values {
        validate_name(value, molten_preserves_core::view::FieldLabel(label))?;
    }
    Ok(())
}

/// At most [`crate::vocab::MAX_DIAGNOSTICS`] diagnostics, whatever their text.
pub fn ensure_diagnostic_count(values: &[String], label: &str) -> crate::failure::Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), crate::vocab::MAX_DIAGNOSTICS, label)?;
    Ok(())
}

/// Pushes one item, denying past `maximum` before the collection grows.
pub fn push_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: u64,
    label: &str,
) -> crate::failure::Result<()> {
    molten_preserves_core::bounded::push(values, value, maximum, label)?;
    Ok(())
}

/// Pushes every item, denying past `maximum` before the collection grows.
pub fn extend_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    items: impl IntoIterator<Item = T>,
    maximum: u64,
    label: &str,
) -> crate::failure::Result<()> {
    let items = items.into_iter().collect::<Vec<_>>();
    molten_preserves_core::bounded::checked_count_sum(values.item_count(), items.len(), maximum, label)?;
    values.extend_items(items);
    Ok(())
}

/// Pushes a diagnostic under the shared diagnostic bound.
pub fn push_note(
    values: &mut impl molten_preserves_core::bounded::VecSink<String>,
    note: impl Into<String>,
    label: &str,
) -> crate::failure::Result<()> {
    push_bounded(values, note.into(), crate::vocab::MAX_DIAGNOSTICS, label)
}

/// The sorted, deduplicated union of `base_refs` and `extra_refs`.
pub fn refs_with_extra(
    base_refs: &[String],
    extra_refs: &[String],
    label: &str,
) -> crate::failure::Result<Vec<String>> {
    validate_refs(base_refs, label)?;
    validate_refs(extra_refs, label)?;
    let mut refs = base_refs.to_vec();
    extend_bounded(&mut refs, extra_refs.iter().cloned(), crate::vocab::MAX_REFS, label)?;
    refs.sort();
    refs.dedup();
    Ok(refs)
}

/// The deterministic stand-in reference for a missing requester or fixture seed.
pub fn synthetic_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
        "retention-synthetic-ref",
        vec![molten_preserves_core::build::string(label)],
    ))
}
