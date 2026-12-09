//! Record readers over `PackedValue` with the denials of the shell's plugin `IOValue` readers.

use molten_preserves_core::bounded::*;
use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use crate::extension::vocab::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of `<label ...>` with exactly `arity` fields.
pub(crate) fn record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    Ok(molten_preserves_core::view::simple_record_fields(value, label, arity)?)
}

/// The fields of `<label ...>` of any arity.
pub(crate) fn record_any<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    match value {
        PackedValue::Record(record) if record.label.as_symbol() == Some(label) => Ok(&record.fields),
        _ => Err(KernelError::invalid_harness(format!("expected <{label} ...>"))),
    }
}

/// The only field of `<label x>`.
fn single<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    let [field] = record(value, label, 1)? else {
        return Err(KernelError::invalid_harness(format!("expected <{label} ...> with arity 1")));
    };
    Ok(field)
}

pub(crate) fn text(value: &PackedValue, field: &str) -> Result<String> {
    Ok(required_string_field(value, field)?)
}

pub(crate) fn items<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue]> {
    Ok(required_sequence_field(value, field)?)
}

/// The string in `<label "...">`.
pub(crate) fn tagged_text(value: &PackedValue, label: &str) -> Result<String> {
    text(single(value, label)?, label)
}

/// The content reference in `<label "blake3:...">`.
pub(crate) fn tagged_ref(value: &PackedValue, label: &str) -> Result<String> {
    let reference = tagged_text(value, label)?;
    rule::reference(&reference, label)?;
    Ok(reference)
}

/// The strings in `<label ["..." ...]>`.
pub(crate) fn tagged_texts(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let entries = items(single(value, label)?, label)?;
    ensure_count_at_most(entries.len(), MAX_PLUGIN_REFS, label)?;
    entries.iter().map(|entry| text(entry, label)).collect()
}

/// The references in `<label ["blake3:..." ...]>`; every entry is read as a string first.
pub(crate) fn tagged_refs(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = tagged_texts(value, label)?;
    rule::references(&values, label)?;
    Ok(values)
}

/// The references in `["blake3:..." ...]`, each read and checked in turn.
pub(crate) fn refs(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let entries = items(value, label)?;
    ensure_count_at_most(entries.len(), MAX_PLUGIN_REFS, label)?;
    let read = |entry: &PackedValue| {
        let reference = text(entry, label)?;
        rule::reference(&reference, label)?;
        Ok(reference)
    };
    entries.iter().map(read).collect()
}

pub(crate) fn whole(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(KernelError::invalid_harness(format!("expected u64 for {field}")));
    };
    integer.to_u64().ok_or_else(|| {
        let decimal = molten_retention_core::codec::numbers::decimal(integer);
        KernelError::invalid_harness(format!("u64 out of range for {field}: The value {decimal} is out of range"))
    })
}

/// The number in `<label n>`.
pub(crate) fn tagged_whole(value: &PackedValue, label: &str) -> Result<u64> {
    whole(single(value, label)?, label)
}

/// The `pass`/`deny` decision in `<label "...">`.
pub(crate) fn tagged_decision(value: &PackedValue, label: &str) -> Result<String> {
    let decision = tagged_text(value, label)?;
    rule::decision(&decision)?;
    Ok(decision)
}

/// `<checks [<check name status> ...]>` with `pass`, `fail`, or `diagnostic` statuses.
pub(crate) fn checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    let entries = items(single(value, "checks")?, "plugin checks")?;
    ensure_count_at_most(entries.len(), MAX_PLUGIN_CHECKS, "plugin checks")?;
    let mut parsed = Vec::with_capacity(entries.len());
    for entry in entries {
        let [name, status] = record(entry, "check", 2)? else {
            return Err(KernelError::invalid_harness("expected <check ...> with arity 2"));
        };
        let name = text(name, "plugin check name")?;
        let status = text(status, "plugin check status")?;
        if !matches!(status.as_str(), PLUGIN_DECISION_PASS | PLUGIN_CHECK_FAIL | "diagnostic") {
            return Err(KernelError::invalid_harness("plugin check status must be pass/fail/diagnostic"));
        }
        parsed.push_limited((name, status), MAX_PLUGIN_CHECKS, "plugin checks")?;
    }
    Ok(parsed)
}

/// The schema id string, which must be `expected`.
pub(crate) fn schema(value: &PackedValue, expected: &str, context: &str) -> Result<()> {
    let actual = text(value, context)?;
    if actual == expected {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!("unsupported {context} schema {actual}; expected {expected}")))
}

/// The reference in `<label <none>>` or `<label <some "blake3:...">>`.
pub(crate) fn tagged_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    optional_ref(single(value, label)?, label)
}

/// `<none>` or `<some "blake3:...">`.
pub(crate) fn optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let Some([inner]) = value.symbol_record_fields("some", 1) else {
        return Err(KernelError::invalid_harness(format!("expected optional ref for {label}")));
    };
    let reference = text(inner, label)?;
    rule::reference(&reference, label)?;
    Ok(Some(reference))
}
