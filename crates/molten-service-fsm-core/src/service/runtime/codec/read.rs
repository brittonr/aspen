//! Field readers and ref checks for suite and report records, mirroring the shell's `IOValue`
//! accessors: a record matches when its label is the symbol and its arity is exact, a sequence
//! field accepts only a sequence, and a string field only a string.

use molten_preserves_core::model::*;

use super::super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The bound on every suite and report collection.
pub(crate) const MAX_RUNTIME_ITEMS: usize = 4096;
/// The bound on the dependency passes of one run.
pub(crate) const MAX_DEPENDENCY_PASSES: usize = 4096;

const _: () = assert!(MAX_RUNTIME_ITEMS <= 100_000);
const _: () = assert!(MAX_DEPENDENCY_PASSES <= 100_000);

/// A worker runtime denial.
pub(crate) fn denial(message: impl Into<String>) -> KernelError {
    KernelError::Runtime(message.into())
}

/// The fields of `<label ...>` with exactly `arity` fields, or the shell's `expected` denial.
pub(crate) fn simple_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or_else(|| denial(format!("expected <{label} ...>")))
}

pub(crate) fn parse_evidence(value: &PackedValue) -> Result<EvidenceInput> {
    let fields = simple_record(value, "evidence", 7)?;
    Ok(EvidenceInput {
        authority_refs: parse_ref_sequence(&fields[0], "authority")?,
        policy_refs: parse_ref_sequence(&fields[1], "policy")?,
        resource_refs: parse_ref_sequence(&fields[2], "resource")?,
        effect_profile_refs: parse_ref_sequence(&fields[3], "effect-profile")?,
        source_gate_refs: parse_ref_sequence(&fields[4], "source-gate")?,
        scheduler_ref: record_optional_ref(&fields[5], "scheduler")?,
        effect_log_refs: parse_ref_sequence(&fields[6], "effect-log")?,
    })
}

/// The values of `<label [value ...]>`, bounded.
pub(crate) fn parse_value_sequence(value: &PackedValue, label: &str) -> Result<Vec<PackedValue>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), label)?;
    Ok(values.to_vec())
}

fn parse_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), label)?;
    values
        .iter()
        .map(|value| crate::wire::checked_ref(value, label, KernelError::Runtime, require_ref))
        .collect()
}

fn field_sequence<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    let fields = simple_record(value, label, 1)?;
    match &fields[0] {
        PackedValue::Sequence(values) => Ok(values),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(denial(format!("expected sequence for {label}"))),
    }
}

/// The single field of `<label value>`.
pub(crate) fn record_value(value: &PackedValue, label: &str) -> Result<PackedValue> {
    Ok(simple_record(value, label, 1)?[0].clone())
}

fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    parse_optional_ref_value(&simple_record(value, label, 1)?[0])
}

/// `<none>`, `<some ref>` or, as the shell has always accepted, a bare ref.
fn parse_optional_ref_value(value: &PackedValue) -> Result<Option<String>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.symbol_record_fields("some", 1) {
        return crate::wire::checked_ref(&some[0], "optional service runtime ref", KernelError::Runtime, require_ref)
            .map(Some);
    }
    crate::wire::checked_ref(value, "optional service runtime ref", KernelError::Runtime, require_ref).map(Some)
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`, bounded.
pub(crate) fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    let values = field_sequence(value, "checks")?;
    ensure_count_at_most(values.len(), "service runtime checks")?;
    values.iter().map(parse_check).collect()
}

fn parse_check(check: &PackedValue) -> Result<(String, String)> {
    let fields = check.symbol_record_fields("check", 2).ok_or_else(|| denial("expected service runtime check"))?;
    Ok((required_string(&fields[0], "check name")?, required_string(&fields[1], "check status")?))
}

pub(crate) fn require_check(
    checks: &[(String, String)],
    name: &str,
    context: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    if molten_preserves_core::view::has_passing_check(checks, name) {
        Ok(())
    } else {
        Err(denial(format!("{} missing passing {name} check", context.as_str())))
    }
}

pub(crate) fn require_schema(
    value: &PackedValue,
    expected: &str,
    field: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let actual = required_string(value, field.as_str())?;
    if actual == expected {
        Ok(())
    } else {
        Err(denial(format!("expected {} {expected}, got {actual}", field.as_str())))
    }
}

pub(crate) fn validate_runtime_evidence(evidence: &EvidenceInput) -> Result<()> {
    validate_refs(&evidence.authority_refs, "service runtime authority ref")?;
    validate_refs(&evidence.policy_refs, "service runtime policy ref")?;
    validate_refs(&evidence.resource_refs, "service runtime resource ref")?;
    validate_refs(&evidence.effect_profile_refs, "service runtime effect profile ref")?;
    validate_refs(&evidence.source_gate_refs, "service runtime source gate ref")?;
    validate_optional_ref(evidence.scheduler_ref.as_deref(), "service runtime scheduler ref")?;
    validate_refs(&evidence.effect_log_refs, "service runtime effect log ref")
}

fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), field)?;
    let label = molten_preserves_core::view::FieldLabel(field);
    for reference in refs {
        require_ref(reference, label)?;
    }
    Ok(())
}

fn validate_optional_ref(reference: Option<&str>, field: &str) -> Result<()> {
    if let Some(reference) = reference {
        require_ref(reference, molten_preserves_core::view::FieldLabel(field))
    } else {
        Ok(())
    }
}

/// Denies a non-canonical ref, nesting the rendered content-ref failure as the shell did.
// r[impl molten.runtime_spine.canonical_content_refs.migration]
fn require_ref(reference: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    validate_content_ref(reference).map_err(|error| {
        denial(format!("expected canonical blake3 content ref for {}: {}", field.as_str(), error.shell_display()))
    })
}

fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    value.as_str().map(String::from).ok_or_else(|| denial(format!("expected string for {field}")))
}

/// Denies a collection of more than [`MAX_RUNTIME_ITEMS`] values.
pub(crate) fn ensure_count_at_most(actual: usize, label: &str) -> Result<()> {
    if actual <= MAX_RUNTIME_ITEMS {
        Ok(())
    } else {
        Err(denial(format!("{label} count {actual} exceeds bound {MAX_RUNTIME_ITEMS}")))
    }
}
