//! Field checks shared by every resource kernel module.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::refusal::*;

#[derive(Clone, Copy)]
pub(crate) struct FieldLabel(pub(crate) &'static str);

#[derive(Clone, Copy)]
pub(crate) struct CountLimit(pub(crate) usize);

/// Require `reference` to be a canonical `blake3:` content ref, naming `field` on refusal.
pub(crate) fn require_ref(reference: &str, field: FieldLabel) -> Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| {
        ResourceError::Field(FieldError::ContentRef {
            field: field.0,
            reference: reference.to_owned(),
            issue,
        })
    })
}

/// Require every ref in `refs` to be canonical.
pub(crate) fn require_refs(refs: &[String], field: &'static str) -> Result<()> {
    refs.iter().try_for_each(|reference| require_ref(reference, FieldLabel(field)))
}

/// Require `reference` to be canonical where the shell named no field.
pub(crate) fn require_bare_ref(reference: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| {
        ResourceError::Field(FieldError::BareContentRef {
            reference: reference.to_owned(),
            issue,
        })
    })
}

/// Whether `reference` is a canonical content ref.
pub(crate) fn is_canonical_ref(reference: &str) -> bool {
    molten_preserves_core::identity::validate_ref(reference).is_ok()
}

/// Require `value` to hold a non-whitespace character.
pub(crate) fn validate_non_empty(value: &str, field: FieldLabel) -> Result<()> {
    if value.trim().is_empty() {
        return Err(ResourceError::Field(FieldError::Empty { field: field.0 }));
    }
    Ok(())
}

/// Require a collection of `count` items to stay within `maximum`:
/// `{subject} count {count} exceeds maximum {maximum}`.
pub(crate) fn ensure_count_at_most(subject: &str, count: usize, maximum: CountLimit) -> Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(count, maximum.0, subject)?;
    Ok(())
}
