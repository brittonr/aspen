//! Field readers for secret records: record shapes, single-field wrappers, reference lists,
//! schema ids, decisions, and check sets.

use molten_preserves_core::model::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::lexicon::*;
use crate::vault::rules::*;

/// The fields of `<label ...>` with exactly `arity` fields.
pub(super) fn fields_of<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    Ok(molten_preserves_core::view::simple_record_fields(value, label, arity)?)
}

/// The string in `<record_name "...">`.
pub(super) fn read_string(
    value: &PackedValue,
    record_name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<String> {
    Ok(molten_preserves_core::view::record_string_field(value, molten_preserves_core::view::RecordField {
        record: record_name,
        field: label.as_str(),
    })?)
}

/// The content reference in `<record_name "blake3:...">`.
pub(super) fn read_ref(
    value: &PackedValue,
    record_name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<String> {
    let text = read_string(value, record_name, label)?;
    validate_ref(&text, label)?;
    Ok(text)
}

/// The optional reference in `<record_name <none>>` or `<record_name <some "blake3:...">>`.
// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
pub(super) fn read_optional_ref(
    value: &PackedValue,
    record_name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<Option<String>> {
    let [inner] = fields_of(value, record_name, 1)? else {
        return Err(KernelError::invalid_harness(format!("expected <{record_name} ...> with arity 1")));
    };
    Ok(molten_preserves_core::view::optional_content_ref_string(inner, label.as_str())?)
}

/// The boolean in `<record_name #t>`.
pub(super) fn read_bool(
    value: &PackedValue,
    record_name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<bool> {
    match fields_of(value, record_name, 1)? {
        [PackedValue::Boolean(flag)] => Ok(*flag),
        _ => Err(KernelError::invalid_harness(format!("expected bool for {}", label.as_str()))),
    }
}

/// The strings in `<record_name ["..." ...]>`, at most [`MAX_SECRET_REFS`] of them.
pub(super) fn read_strings(
    value: &PackedValue,
    record_name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<Vec<String>> {
    let label = label.as_str();
    let [inner] = fields_of(value, record_name, 1)? else {
        return Err(KernelError::invalid_harness(format!("expected <{record_name} ...> with arity 1")));
    };
    let values = molten_preserves_core::view::required_sequence_field(inner, label)?;
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), MAX_SECRET_REFS, label)?;
    let strings = values.iter().map(|item| molten_preserves_core::view::required_string_field(item, label));
    Ok(strings.collect::<core::result::Result<Vec<_>, _>>()?)
}

/// The references in `<record_name ["blake3:..." ...]>`: every item is a string before any is
/// checked as a reference.
pub(super) fn read_refs(
    value: &PackedValue,
    record_name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<Vec<String>> {
    let refs = read_strings(value, record_name, label)?;
    validate_refs(&refs, label.as_str())?;
    Ok(refs)
}

pub(super) fn read_diagnostics(value: &PackedValue) -> Result<Vec<String>> {
    read_strings(value, "diagnostics", molten_preserves_core::view::FieldLabel("diagnostics"))
}

/// `<decision "pass">` or `<decision "deny">`.
pub(super) fn read_decision(value: &PackedValue) -> Result<String> {
    let decision = read_string(value, "decision", molten_preserves_core::view::FieldLabel("decision"))?;
    if decision == "pass" || decision == "deny" {
        Ok(decision)
    } else {
        Err(KernelError::invalid_harness(format!("unsupported secrets decision {decision}")))
    }
}

pub(super) fn require_schema(
    value: &PackedValue,
    expected: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let label = label.as_str();
    let actual = molten_preserves_core::view::required_string_field(value, label)?;
    if actual == expected {
        Ok(())
    } else {
        Err(KernelError::invalid_harness(format!("unsupported {label} schema {actual}; expected {expected}")))
    }
}

/// Requires check names only: this establishes record shape, not verification. Statuses, including
/// a constant `pass` on a denial label, are producer-described; admission uses the decision and
/// bound refs.
pub(super) fn require_checks(value: &PackedValue, expected: &[&str]) -> Result<()> {
    let [inner] = fields_of(value, "checks", 1)? else {
        return Err(KernelError::invalid_harness("expected <checks ...> with arity 1"));
    };
    let values = molten_preserves_core::view::required_sequence_field(inner, "checks")?;
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), MAX_SECRET_REFS, "checks")?;
    let mut seen = alloc::collections::BTreeSet::new();
    for item in values {
        seen.insert(check_name(item)?);
    }
    match expected.iter().find(|name| !seen.contains(**name)) {
        Some(name) => Err(KernelError::invalid_harness(format!("missing secrets check {name}"))),
        None => Ok(()),
    }
}

/// The name of `<check name status>` whose status is `pass` or `fail`.
fn check_name(item: &PackedValue) -> Result<String> {
    let [name, status] = fields_of(item, "check", 2)? else {
        return Err(KernelError::invalid_harness("expected <check ...> with arity 2"));
    };
    let name = molten_preserves_core::view::required_string_field(name, "check name")?;
    let status = molten_preserves_core::view::required_string_field(status, "check status")?;
    if status != "pass" && status != "fail" {
        return Err(KernelError::invalid_harness(format!("unsupported check status {status}")));
    }
    Ok(name)
}
