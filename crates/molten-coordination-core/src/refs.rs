//! Field checks shared by coordination values: non-empty fields and canonical content refs.

use crate::error::CoordinationError;
use crate::error::Result;

pub fn validate_non_empty(value: &str, label: &'static str) -> Result<()> {
    if value.is_empty() {
        return Err(CoordinationError::EmptyField { label });
    }
    Ok(())
}

// r[impl molten.runtime_spine.canonical_content_refs.migration]
/// A non-empty canonical `blake3:` content ref.
pub fn validate_ref(value: &str, label: &'static str) -> Result<()> {
    validate_non_empty(value, label)?;
    molten_preserves_core::identity::validate_ref(value).map_err(|issue| CoordinationError::ContentRef {
        label,
        value: value.to_owned(),
        issue,
    })
}
