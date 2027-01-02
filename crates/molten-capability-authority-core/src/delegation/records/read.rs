//! Field readers for authority records, denying with the messages of the shell's authority parser.

use molten_preserves_core::model::*;

use crate::delegation::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

/// The fields of `<{label} ...>` with exactly `arity` fields, denied with the fixed `denial`.
pub(super) fn fields_or<'a>(
    value: &'a PackedValue,
    label: RecordTag<'_>,
    arity: u64,
    denial: &'static str,
) -> Result<&'a [PackedValue]> {
    value.symbol_record_fields(label.0, arity).ok_or(KernelError::Denied(denial))
}

/// The string in `<{label} "...">`.
pub(super) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_text(labelled(value, label)?, label)
}

/// The integer in `<{label} n>`.
pub(super) fn record_u64(value: &PackedValue, label: &str) -> Result<u64> {
    required_u64(labelled(value, label)?, label)
}

/// The items of `<{label} [...]>`.
pub(super) fn field_sequence<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    Ok(molten_preserves_core::view::required_sequence_field(labelled(value, label)?, label)?)
}

/// The canonical references in `<{label} ["blake3:..." ...]>`.
pub(super) fn ref_sequence(value: &PackedValue, label: &'static str) -> Result<Vec<String>> {
    field_sequence(value, label)?
        .iter()
        .map(|item| {
            let reference = required_text(item, label)?;
            require_ref(&reference, crate::wire::FieldLabel(label))?;
            Ok(reference)
        })
        .collect()
}

/// `<none>` or `<some n>`.
pub(super) fn optional_u64(value: &PackedValue) -> Result<Option<u64>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let Some([inner]) = value.symbol_record_fields("some", 1) else {
        return Err(KernelError::Denied("expected optional u64"));
    };
    required_u64(inner, "optional u64").map(Some)
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub(super) fn checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    field_sequence(value, "checks")?
        .iter()
        .map(|check| {
            let fields = fields_or(check, crate::wire::RecordTag("check"), 2, "expected authority check")?;
            Ok((required_text(&fields[0], "check name")?, required_text(&fields[1], "check status")?))
        })
        .collect()
}

pub(super) fn require_check(checks: &[(String, String)], name: &'static str) -> Result<()> {
    if molten_preserves_core::view::has_passing_check(checks, name) {
        return Ok(());
    }
    Err(RecordError::MissingPassingCheck { check: name }.into())
}

/// Denies a schema string other than `expected` as `expected {field} {expected}, got {actual}`.
pub(super) fn require_schema(value: &PackedValue, expected: &'static str, field: FieldLabel) -> Result<()> {
    let field = field.0;
    let actual = required_text(value, field)?;
    if actual == expected {
        return Ok(());
    }
    Err(RecordError::SchemaMismatch {
        field,
        expected,
        actual,
    }
    .into())
}

/// The authority recorded by an `<authority-bound-assertion <authority "..."> value>`, if `value`
/// is one.
pub fn bound_principal_ref(value: &PackedValue) -> Option<String> {
    let fields = value.symbol_record_fields("authority-bound-assertion", 2)?;
    record_string(&fields[0], "authority").ok()
}
