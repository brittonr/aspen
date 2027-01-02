//! Content-reference validation reported with the shell's established diagnostics.

use molten_preserves_core::identity::*;

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Accepts exactly a canonical `blake3:<64 lowercase hex>` content reference.
pub fn validate_content_ref(value: &str) -> Result<()> {
    validate_ref(value).map_err(|error| KernelError::Invalid(ref_diagnostic(value, error)))
}

/// Whether `value` is a canonical content reference.
pub fn is_content_ref(value: &str) -> bool {
    validate_ref(value).is_ok()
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
pub fn require_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.trim().is_empty() {
        Err(KernelError::invalid(format!("{} must not be empty", field.as_str())))
    } else {
        Ok(())
    }
}

/// Validates a canonical `blake3:` ref under a domain label.
pub(crate) fn validate_labeled_ref(reference: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    validate_content_ref(reference).map_err(|error| {
        KernelError::invalid(format!("invalid {} ref {reference}: {}", label.as_str(), error.nested()))
    })
}
