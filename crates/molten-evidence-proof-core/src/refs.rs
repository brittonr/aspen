//! Content-reference validation reported with the shell's established diagnostics.

use molten_preserves_core::identity::BLAKE3_REF_PREFIX;
use molten_preserves_core::identity::RefError;

use crate::error::EvidenceError;
use crate::error::Result;

/// Accepts exactly a canonical `blake3:<64 lowercase hex>` content reference.
pub fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value)
        .map_err(|error| EvidenceError::Invalid(ref_diagnostic(value, error)))
}

/// Whether `value` is a canonical content reference.
pub fn is_content_ref(value: &str) -> bool {
    molten_preserves_core::identity::validate_ref(value).is_ok()
}

fn ref_diagnostic(value: &str, error: RefError) -> String {
    match error {
        RefError::MissingPrefix => format!("content ref must start with {BLAKE3_REF_PREFIX}, got {value}"),
        RefError::DigestLength => {
            format!("content ref must be {BLAKE3_REF_PREFIX}<64 lowercase hex chars>, got {value}")
        }
        RefError::DigestCharacter => format!("content ref must use lowercase hex chars, got {value}"),
    }
}

/// Refuses a blank field with the kernel's `<field> must not be empty` diagnostic.
pub fn require_non_empty(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(EvidenceError::invalid(format!("{field} must not be empty")))
    } else {
        Ok(())
    }
}
