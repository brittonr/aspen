//! Structured record, check-list, and embedded-value readers for retention artifacts.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn denial(message: impl Into<String>) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(message)
}

/// `<label ["text" ...]>`.
pub fn record_string_sequence(value: &PackedValue, label: &str) -> crate::failure::Result<Vec<String>> {
    let PackedValue::Sequence(entries) = super::reader::single(value, label)? else {
        return Err(denial(format!("expected sequence for {label}")));
    };
    let mut values = Vec::new();
    for entry in entries {
        crate::guard::push_bounded(
            &mut values,
            super::reader::required_string(entry, label)?,
            crate::vocab::MAX_REFS,
            "retention string sequence",
        )?;
    }
    Ok(values)
}

/// `<label ["blake3:..." ...]>`.
pub fn record_ref_sequence(value: &PackedValue, label: &str) -> crate::failure::Result<Vec<String>> {
    let refs = record_string_sequence(value, label)?;
    crate::guard::validate_refs(&refs, label)?;
    Ok(refs)
}

/// The schema-id string `expected`.
pub fn require_schema(
    value: &PackedValue,
    expected: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> crate::failure::Result<()> {
    let label = label.as_str();
    let actual = super::reader::required_string(value, label)?;
    if actual == expected {
        return Ok(());
    }
    Err(denial(format!("expected {label} {expected}, got {actual}")))
}

/// `<object "blake3:..." "kind">`.
pub fn parse_object_value(value: &PackedValue) -> crate::failure::Result<(String, String)> {
    let [reference, kind] = super::reader::expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("object"),
        2,
        "expected object record",
    )?
    else {
        return Err(denial("expected object record"));
    };
    let object_ref = super::reader::required_string(reference, "object ref")?;
    crate::guard::require_ref(&object_ref, molten_preserves_core::view::FieldLabel("object ref"))?;
    let object_kind = super::reader::required_string(kind, "object kind")?;
    crate::guard::validate_name(&object_kind, molten_preserves_core::view::FieldLabel("object kind"))?;
    Ok((object_ref, object_kind))
}

/// `<label <none> "status">` or `<label <some "blake3:..."> "status">` with an audit step status.
pub fn record_optional_ref_with_status(
    value: &PackedValue,
    label: &str,
) -> crate::failure::Result<(Option<String>, String)> {
    let field_label = molten_preserves_core::view::FieldLabel(label);
    let message = format!("expected retention GC audit {label} record");
    let [link, status] = super::reader::expect_fields(value, field_label, 2, &message)? else {
        return Err(denial(message));
    };
    let reference = match super::reader::optional_inner(link, "ref", field_label)? {
        Some(inner) => {
            let reference = super::reader::required_string(inner, label)?;
            crate::guard::require_ref(&reference, field_label)?;
            Some(reference)
        }
        None => None,
    };
    let status = super::reader::required_string(status, label)?;
    crate::vocab::validate_audit_step_status(&status, field_label)?;
    Ok((reference, status))
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub fn parse_checks(value: &PackedValue) -> crate::failure::Result<Vec<(String, String)>> {
    let [entries] = super::reader::expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("checks"),
        1,
        "expected checks record",
    )?
    else {
        return Err(denial("expected checks record"));
    };
    let PackedValue::Sequence(entries) = entries else {
        return Err(denial("expected checks sequence"));
    };
    let mut checks = Vec::new();
    for entry in entries {
        let [name, status] = super::reader::expect_fields(
            entry,
            molten_preserves_core::view::FieldLabel("check"),
            2,
            "expected check record",
        )?
        else {
            return Err(denial("expected check record"));
        };
        let pair = (
            super::reader::required_string(name, "check name")?,
            super::reader::required_string(status, "check status")?,
        );
        crate::guard::push_bounded(&mut checks, pair, crate::vocab::MAX_REFS, "retention checks")?;
    }
    debug_assert_eq!(checks.len(), entries.len());
    debug_assert!(u64::try_from(checks.len()).is_ok_and(|n| n <= crate::vocab::MAX_REFS));
    Ok(checks)
}

/// `name` is among `checks` with status `pass`.
pub fn require_check(
    checks: &[(String, String)],
    name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> crate::failure::Result<()> {
    if checks.iter().any(|(check_name, status)| check_name == name && status == "pass") {
        return Ok(());
    }
    Err(denial(format!("{} missing pass check {name}", label.as_str())))
}

/// `<label "blake3:..." value>` whose reference is the identity of the embedded value.
pub fn embedded_value<'a>(value: &'a PackedValue, label: &str) -> crate::failure::Result<(String, &'a PackedValue)> {
    let field_label = molten_preserves_core::view::FieldLabel(label);
    let message = format!("expected embedded {label}");
    let [reference, embedded] = super::reader::expect_fields(value, field_label, 2, &message)? else {
        return Err(denial(message));
    };
    let value_ref = super::reader::required_string(reference, label)?;
    crate::guard::require_ref(&value_ref, field_label)?;
    if molten_preserves_core::build::canonical_hash(embedded) != value_ref {
        return Err(denial(format!("embedded {label} ref mismatch")));
    }
    Ok((value_ref, embedded))
}
