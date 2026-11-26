//! Field checks shared by every resource kernel module.

use molten_preserves_core::identity::validate_ref;

use crate::error::ResourceError;
use crate::error::Result;

/// Require `reference` to be a canonical `blake3:` content ref, naming `field` on refusal.
pub(crate) fn require_ref(reference: &str, field: &'static str) -> Result<()> {
    validate_ref(reference).map_err(|issue| ResourceError::ContentRef {
        field,
        reference: reference.to_owned(),
        issue,
    })
}

/// Require every ref in `refs` to be canonical.
pub(crate) fn require_refs(refs: &[String], field: &'static str) -> Result<()> {
    refs.iter().try_for_each(|reference| require_ref(reference, field))
}

/// Require `value` to hold a non-whitespace character.
pub(crate) fn validate_non_empty(value: &str, field: &'static str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(ResourceError::Empty { field });
    }
    Ok(())
}

/// Require a collection of `count` items to stay within `maximum`.
pub(crate) fn ensure_count_at_most(subject: &'static str, count: usize, maximum: usize) -> Result<()> {
    if count > maximum {
        return Err(ResourceError::CountExceeds {
            subject,
            count,
            maximum,
        });
    }
    Ok(())
}
