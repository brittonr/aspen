//! Field builders and reference checks shared by the session, handoff, promotion, and
//! subscription receipts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `<label "value">`.
pub(super) fn field(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    record(label.as_str(), vec![string(value)])
}

/// `<label ["value" ...]>`.
pub(super) fn list_field(label: &str, values: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(values)])
}

/// `<label value>` for a `u64`.
pub(super) fn u64_field(label: &str, value: u64) -> PackedValue {
    record(label, vec![u64_value(value)])
}

/// Admits a canonical `blake3:` content reference, denying with the shell's
/// `validate_content_ref` message.
pub(super) fn validate_ref(reference: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(reference)
        .map_err(|error| KernelError::invalid_harness(format!("{error}, got {reference}")))
}
