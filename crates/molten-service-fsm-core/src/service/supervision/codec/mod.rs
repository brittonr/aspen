//! Field readers and value builders for the supervision records.
//!
//! The readers mirror the shell's `IOValue` accessors: a record is read only when its label is the
//! given symbol with the exact arity, strings are Preserves strings (never symbols), sequences are
//! Preserves sequences (never sets), and every denial keeps the shell's message.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The largest number of items any supervision collection may hold.
pub(super) const MAX_SUPERVISION_ITEMS: usize = 4096;

const _: () = assert!(MAX_SUPERVISION_ITEMS <= 100_000);

/// A supervision denial carrying the shell's message.
pub(super) fn denied(message: impl Into<String>) -> ServiceFsmError {
    ServiceFsmError::Supervision(message.into())
}

/// The fields of `<label ...>` with exactly `arity` fields, or a denial with `message`.
pub(super) fn record_fields<'a>(
    value: &'a PackedValue,
    label: &str,
    arity: u64,
    message: &str,
) -> Result<&'a [PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or_else(|| denied(message))
}

/// The single field of `<label VALUE>`, or a denial naming `shape`.
fn single_field<'a>(value: &'a PackedValue, label: &str, shape: &str) -> Result<&'a PackedValue> {
    let fields = value.symbol_record_fields(label, 1).ok_or_else(|| denied(format!("expected <{label} {shape}>")))?;
    Ok(&fields[0])
}

pub(super) fn ensure_count_at_most(actual: usize, label: &str) -> Result<()> {
    if actual <= MAX_SUPERVISION_ITEMS {
        Ok(())
    } else {
        Err(denied(format!("{label} count {actual} exceeds bound {MAX_SUPERVISION_ITEMS}")))
    }
}

pub(super) fn count_as_u64(count: usize, label: &str) -> Result<u64> {
    u64::try_from(count).map_err(|_| denied(format!("{label} does not fit u64")))
}

pub(super) fn record_value(value: &PackedValue, label: &str) -> Result<PackedValue> {
    single_field(value, label, "...").cloned()
}

pub(super) fn record_u64(value: &PackedValue, label: &str) -> Result<u64> {
    let field = single_field(value, label, "N")?;
    crate::wire::as_u64(field)
        .ok_or_else(|| denied(format!("expected u64 for {label}")))?
        .map_err(|error| denied(format!("u64 out of range for {label}: {error}")))
}

pub(super) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(single_field(value, label, "STRING")?, label)
}

pub(super) fn record_ref(value: &PackedValue, label: &str) -> Result<String> {
    let reference = record_string(value, label)?;
    require_ref(&reference, label)?;
    Ok(reference)
}

/// The `<none>` / `<some STRING>` field of `<label OPTION>`; `kind` names the denial.
fn record_optional<'a>(value: &'a PackedValue, label: &str, kind: &str) -> Result<Option<&'a PackedValue>> {
    let field = single_field(value, label, "OPTION")?;
    if field.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let some = record_fields(field, "some", 1, &format!("expected optional {kind} for {label}"))?;
    Ok(Some(&some[0]))
}

pub(super) fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    let Some(field) = record_optional(value, label, "ref")? else {
        return Ok(None);
    };
    let reference = required_string(field, label)?;
    require_ref(&reference, label)?;
    Ok(Some(reference))
}

pub(super) fn record_optional_string(value: &PackedValue, label: &str) -> Result<Option<String>> {
    record_optional(value, label, "string")?.map(|field| required_string(field, label)).transpose()
}

pub(super) fn field_sequence<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    match single_field(value, label, "[...]")? {
        PackedValue::Sequence(values) => Ok(values.as_slice()),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(denied(format!("expected sequence for {label}"))),
    }
}

pub(super) fn parse_value_sequence(value: &PackedValue, label: &str) -> Result<Vec<PackedValue>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), label)?;
    Ok(values.to_vec())
}

pub(super) fn parse_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    let refs = values.iter().map(|value| required_ref(value, label)).collect::<Result<Vec<_>>>()?;
    validate_refs(&refs, label)?;
    Ok(refs)
}

pub(super) fn parse_string_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), label)?;
    values.iter().map(|value| required_string(value, label)).collect()
}

pub(super) fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    let checks = field_sequence(value, "checks")?;
    ensure_count_at_most(checks.len(), "checks")?;
    let mut parsed = Vec::with_capacity(checks.len());
    for check in checks {
        let check_fields = record_fields(check, "check", 2, "expected <check NAME STATUS>")?;
        parsed.push((
            required_string(&check_fields[0], "check name")?,
            required_string(&check_fields[1], "check status")?,
        ));
    }
    Ok(parsed)
}

pub(super) fn require_schema(value: &PackedValue, expected: &str, label: &str) -> Result<()> {
    let actual = required_string(value, label)?;
    if actual == expected {
        Ok(())
    } else {
        Err(denied(format!("expected {expected} for {label}, got {actual}")))
    }
}

pub(super) fn require_check(checks: &[(String, String)], name: &str, label: &str) -> Result<()> {
    if molten_preserves_core::view::has_passing_check(checks, name) {
        return Ok(());
    }
    Err(denied(format!("missing passing check {name} for {label}")))
}

pub(super) fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), label)?;
    for reference in refs {
        require_ref(reference, label)?;
    }
    Ok(())
}

pub(super) fn validate_optional_ref(reference: Option<&str>, label: &str) -> Result<()> {
    reference.map_or(Ok(()), |reference| require_ref(reference, label))
}

pub(super) fn validate_service_id(value: &str, label: &str) -> Result<()> {
    if value.starts_with("svc:") {
        Ok(())
    } else {
        Err(denied(format!("expected svc: service id for {label}, got {value}")))
    }
}

pub(super) fn validate_decision(decision: &str, label: &str) -> Result<()> {
    if matches!(decision, "pass" | "deny") {
        Ok(())
    } else {
        Err(denied(format!("unsupported {label} {decision}")))
    }
}

pub(super) fn validate_restart_decision(decision: &str, label: &str) -> Result<()> {
    if matches!(decision, "pass" | "deny" | "backoff") {
        Ok(())
    } else {
        Err(denied(format!("unsupported {label} {decision}")))
    }
}

fn required_ref(value: &PackedValue, label: &str) -> Result<String> {
    let reference = required_string(value, label)?;
    require_ref(&reference, label)?;
    Ok(reference)
}

/// Denies a non-canonical reference, nesting the rendered content-ref failure as the shell did.
pub(super) fn require_ref(reference: &str, label: &str) -> Result<()> {
    crate::denial::validate_content_ref(reference).map_err(|error| {
        denied(format!("expected canonical content ref for {label}, got {reference}: {}", error.shell_display()))
    })
}

pub(super) fn required_string(value: &PackedValue, label: &str) -> Result<String> {
    value.as_str().map(str::to_owned).ok_or_else(|| denied(format!("expected string for {label}")))
}

/// `<label [STRING ...]>`.
pub(super) fn refs_field(label: &str, refs: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(refs)])
}

/// `<label STRING>`.
pub(super) fn string_field(label: &str, value: &str) -> PackedValue {
    record(label, vec![string(value)])
}

/// `<label [VALUE ...]>`.
pub(super) fn values_field(label: &str, values: &[PackedValue]) -> PackedValue {
    record(label, vec![sequence(values.to_vec())])
}

/// `<label N>`.
pub(super) fn u64_field(label: &str, value: u64) -> PackedValue {
    record(label, vec![u64_value(value)])
}
