//! Record readers over `PackedValue` that mirror the `molten` rail's `IOValue` parsers.
//!
//! Each reader accepts exactly the values the rail parser of the same name accepts, returns the
//! same result, and denies with a [`ViewError`] whose `Display` is the rail's `Failure` message and
//! whose class ([`crate::fault::Classified`]) is the rail's `Failure` class. The shell converts it
//! with `From<ViewError> for Failure` in `molten-node-host`; see [`crate::fault`] for how kernel
//! error enums wrap it.
//!
//! The rail keeps its own `IOValue` traversal rather than converting to `PackedValue` and calling
//! these readers. Rail parsers run on every record a shell decodes, and today borrow or shallowly
//! clone `IOValue` children; delegating would deep-copy the whole value, strings included, before
//! each read. Instead the rail builds its denials from [`ViewError`] and re-exports the typed ids,
//! so messages and id rules have one source, and a bounded differential property in the rail's
//! tests holds the two traversals to identical accept/deny decisions, results and messages.

pub use crate::shape::*;

/// Shared `PackedValue` codec helpers for optional `u64` values, non-empty strings, and check sets.
pub mod codec {
    use alloc::borrow::ToOwned;

    /// `<none>` or `<some n>`.
    pub fn optional_u64_value(value: Option<u64>) -> crate::model::PackedValue {
        match value {
            None => crate::build::record(crate::identity::NONE_LABEL, alloc::vec::Vec::new()),
            Some(number) => {
                crate::build::record(crate::identity::SOME_LABEL, alloc::vec![crate::build::u64_value(number)])
            }
        }
    }

    /// Rejects an empty string as `{field} cannot be empty`.
    pub fn require_non_empty(value: &str, field: crate::view::FieldLabel<'_>) -> Result<(), crate::view::ViewError> {
        if value.is_empty() {
            Err(crate::view::ViewError::EmptyId {
                label: field.as_str().to_owned(),
            })
        } else {
            Ok(())
        }
    }

    /// Requires `expected` to appear in `checks`, denying as `{context} missing {expected} check`.
    pub fn require_check(
        checks: &[alloc::string::String],
        expected: &str,
        context: crate::view::FieldLabel<'_>,
    ) -> Result<(), crate::view::ViewError> {
        if checks.iter().any(|check| check == expected) {
            return Ok(());
        }
        Err(crate::view::ViewError::ExpectedCheck {
            context: context.as_str().to_owned(),
            expected: expected.to_owned(),
        })
    }
}
