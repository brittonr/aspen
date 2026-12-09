//! Record readers shared by every artifact parser, with the messages the shell parsers produced.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn denial(message: impl Into<String>) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(message)
}

/// The fields of `<label ...>` with exactly `arity` fields, or `message`.
pub fn expect_fields<'a>(
    value: &'a PackedValue,
    label: &str,
    arity: u64,
    message: &str,
) -> crate::failure::Result<&'a [PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or_else(|| denial(message))
}

/// The single field of `<label value>`.
fn single<'a>(value: &'a PackedValue, label: &str) -> crate::failure::Result<&'a PackedValue> {
    let fields = expect_fields(value, label, 1, &format!("expected <{label} ...>"))?;
    fields.first().ok_or_else(|| denial(format!("expected <{label} ...>")))
}

pub fn required_string(value: &PackedValue, label: &str) -> crate::failure::Result<String> {
    value.as_str().map(str::to_string).ok_or_else(|| denial(format!("expected string for {label}")))
}

/// `<label "text">`.
pub fn record_string(value: &PackedValue, label: &str) -> crate::failure::Result<String> {
    required_string(single(value, label)?, label)
}

/// `<label "blake3:...">`.
pub fn record_ref(value: &PackedValue, label: &str) -> crate::failure::Result<String> {
    let reference = record_string(value, label)?;
    crate::guard::require_ref(&reference, label)?;
    Ok(reference)
}

/// `<label "pass">` or `<label "deny">`.
pub fn record_pass_bool(value: &PackedValue, label: &str) -> crate::failure::Result<bool> {
    match record_string(value, label)?.as_str() {
        "pass" => Ok(true),
        "deny" => Ok(false),
        other => Err(denial(format!("expected pass or deny for {label}, got {other}"))),
    }
}

/// The inner value of `<some value>`, `None` for `<none>`, or the `<some ...>` shape denial.
fn optional_inner<'a>(
    value: &'a PackedValue,
    kind: &str,
    label: &str,
) -> crate::failure::Result<Option<&'a PackedValue>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let fields = expect_fields(value, "some", 1, &format!("expected optional {kind} for {label}"))?;
    Ok(fields.first())
}

/// `<label <none>>` or `<label <some "blake3:...">>`.
pub fn record_optional_ref(value: &PackedValue, label: &str) -> crate::failure::Result<Option<String>> {
    let Some(inner) = optional_inner(single(value, label)?, "ref", label)? else {
        return Ok(None);
    };
    let reference = required_string(inner, label)?;
    crate::guard::require_ref(&reference, label)?;
    Ok(Some(reference))
}

/// `<none>` or `<some "text">`.
pub fn optional_record_string(value: &PackedValue, label: &str) -> crate::failure::Result<Option<String>> {
    let Some(inner) = optional_inner(value, "string", label)? else {
        return Ok(None);
    };
    required_string(inner, label).map(Some)
}

/// `<label <none>>` or `<label <some "text">>`.
pub fn record_optional_string(value: &PackedValue, label: &str) -> crate::failure::Result<Option<String>> {
    let fields = expect_fields(value, label, 1, &format!("expected {label} record"))?;
    let inner = fields.first().ok_or_else(|| denial(format!("expected {label} record")))?;
    optional_record_string(inner, label)
}

/// The unsigned integer in `value`, with the shell's denials.
fn required_u64(value: &PackedValue, label: &str) -> crate::failure::Result<u64> {
    let PackedValue::SignedInteger(number) = value else {
        return Err(denial(format!("expected u64 for {label}")));
    };
    number.to_u64().ok_or_else(|| {
        denial(format!(
            "u64 out of range for {label}: The value {} is out of range",
            super::numbers::decimal(number)
        ))
    })
}

/// `<label n>`.
pub fn record_u64(value: &PackedValue, label: &str) -> crate::failure::Result<u64> {
    required_u64(single(value, label)?, label)
}

/// `<label <none>>` or `<label <some n>>`.
pub fn record_optional_u64(value: &PackedValue, label: &str) -> crate::failure::Result<Option<u64>> {
    let Some(inner) = optional_inner(single(value, label)?, "u64", label)? else {
        return Ok(None);
    };
    required_u64(inner, label).map(Some)
}

/// `<label ["text" ...]>`.
pub fn record_string_sequence(value: &PackedValue, label: &str) -> crate::failure::Result<Vec<String>> {
    let PackedValue::Sequence(entries) = single(value, label)? else {
        return Err(denial(format!("expected sequence for {label}")));
    };
    let mut values = Vec::new();
    for entry in entries {
        crate::guard::push_bounded(
            &mut values,
            required_string(entry, label)?,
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
pub fn require_schema(value: &PackedValue, expected: &str, label: &str) -> crate::failure::Result<()> {
    let actual = required_string(value, label)?;
    if actual == expected {
        return Ok(());
    }
    Err(denial(format!("expected {label} {expected}, got {actual}")))
}

/// `<object "blake3:..." "kind">`.
pub fn parse_object_value(value: &PackedValue) -> crate::failure::Result<(String, String)> {
    let [reference, kind] = expect_fields(value, "object", 2, "expected object record")? else {
        return Err(denial("expected object record"));
    };
    let object_ref = required_string(reference, "object ref")?;
    crate::guard::require_ref(&object_ref, "object ref")?;
    let object_kind = required_string(kind, "object kind")?;
    crate::guard::validate_name(&object_kind, "object kind")?;
    Ok((object_ref, object_kind))
}

/// `<label <none> "status">` or `<label <some "blake3:..."> "status">` with an audit step status.
pub fn record_optional_ref_with_status(
    value: &PackedValue,
    label: &str,
) -> crate::failure::Result<(Option<String>, String)> {
    let message = format!("expected retention GC audit {label} record");
    let [link, status] = expect_fields(value, label, 2, &message)? else {
        return Err(denial(message));
    };
    let reference = match optional_inner(link, "ref", label)? {
        Some(inner) => {
            let reference = required_string(inner, label)?;
            crate::guard::require_ref(&reference, label)?;
            Some(reference)
        }
        None => None,
    };
    let status = required_string(status, label)?;
    crate::vocab::validate_audit_step_status(&status, label)?;
    Ok((reference, status))
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub fn parse_checks(value: &PackedValue) -> crate::failure::Result<Vec<(String, String)>> {
    let [entries] = expect_fields(value, "checks", 1, "expected checks record")? else {
        return Err(denial("expected checks record"));
    };
    let PackedValue::Sequence(entries) = entries else {
        return Err(denial("expected checks sequence"));
    };
    let mut checks = Vec::new();
    for entry in entries {
        let [name, status] = expect_fields(entry, "check", 2, "expected check record")? else {
            return Err(denial("expected check record"));
        };
        let pair = (required_string(name, "check name")?, required_string(status, "check status")?);
        crate::guard::push_bounded(&mut checks, pair, crate::vocab::MAX_REFS, "retention checks")?;
    }
    Ok(checks)
}

/// `name` is among `checks` with status `pass`.
pub fn require_check(checks: &[(String, String)], name: &str, label: &str) -> crate::failure::Result<()> {
    if checks.iter().any(|(check_name, status)| check_name == name && status == "pass") {
        return Ok(());
    }
    Err(denial(format!("{label} missing pass check {name}")))
}

/// `<label "blake3:..." value>` whose reference is the identity of the embedded value.
pub fn embedded_value<'a>(value: &'a PackedValue, label: &str) -> crate::failure::Result<(String, &'a PackedValue)> {
    let message = format!("expected embedded {label}");
    let [reference, embedded] = expect_fields(value, label, 2, &message)? else {
        return Err(denial(message));
    };
    let value_ref = required_string(reference, label)?;
    crate::guard::require_ref(&value_ref, label)?;
    if molten_preserves_core::build::canonical_hash(embedded) != value_ref {
        return Err(denial(format!("embedded {label} ref mismatch")));
    }
    Ok((value_ref, embedded))
}
