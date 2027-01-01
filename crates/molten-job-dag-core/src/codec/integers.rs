//! Unsigned integer fields, refused with the shell's `u64` text.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type PackedValue = molten_preserves_core::model::PackedValue;
use crate::denial::*;

/// The `u64` a value carries: `expected u64 for {field}`, or `u64 out of range for {field}: The
/// value {n} is out of range` for an integer outside `0..=u64::MAX`, as the shell rendered it.
pub(crate) fn required_u64_value(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(WorkflowError::rejected(format!("expected u64 for {field}")));
    };
    integer.to_u64().ok_or_else(|| {
        WorkflowError::rejected(format!(
            "u64 out of range for {field}: The value {} is out of range",
            integer.to_decimal_string()
        ))
    })
}
