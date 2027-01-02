//! Field readers for effect records, denying with the messages of the shell's effect parser.

use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use super::super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

const DECLARED_EFFECT_LEGACY_FIELD_COUNT: u64 = 4;
const DECLARED_EFFECT_FIELD_COUNT: u64 = 6;
const DECLARED_EFFECT_LEGACY_EVIDENCE_INDEX: usize = 3;
const DECLARED_EFFECT_EVIDENCE_INDEX: usize = 5;

/// The fields of `<{label} ...>` with exactly `arity` fields.
pub(super) fn fields<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    Ok(simple_record_fields(value, label, arity)?)
}

pub(super) fn required_ref(value: &PackedValue, field: &'static str) -> Result<String> {
    let reference = required_text(value, field)?;
    require_ref(&reference, crate::wire::FieldLabel(field))?;
    Ok(reference)
}

/// The string in `<{label} "...">`, reported as `field`.
pub(super) fn record_text(value: &PackedValue, label: RecordTag<'_>, field: &str) -> Result<String> {
    required_text(single_record_field(value, label.0)?, field)
}

/// The canonical reference in `<{label} "blake3:...">`, reported as `field`.
pub(super) fn record_ref(value: &PackedValue, label: RecordTag<'_>, field: &'static str) -> Result<String> {
    required_ref(single_record_field(value, label.0)?, field)
}

/// The boolean in `<{label} flag>`, reported as `field`.
pub(super) fn record_bool(value: &PackedValue, label: RecordTag<'_>, field: &'static str) -> Result<bool> {
    match single_record_field(value, label.0)? {
        PackedValue::Boolean(flag) => Ok(*flag),
        PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(RecordError::ExpectedBoolean { field }.into()),
    }
}

/// `<none>`, `<some "blake3:...">`, or a bare reference string.
pub(super) fn optional_ref(value: &PackedValue) -> Result<Option<String>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let inner = value.symbol_record_fields("some", 1).map_or(value, |some| &some[0]);
    required_ref(inner, "optional ref").map(Some)
}

/// The optional reference in `<{label} optional>`.
pub(super) fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    optional_ref(single_record_field(value, label)?)
}

/// `<none>`, `<some n>`, or a bare integer.
pub(super) fn optional_u64(value: &PackedValue) -> Result<Option<u64>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let inner = value.symbol_record_fields("some", 1).map_or(value, |some| &some[0]);
    required_u64(inner, "optional u64").map(Some)
}

/// The items of `<{label} [...]>`.
fn record_items<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    Ok(required_sequence_field(single_record_field(value, label)?, label)?)
}

/// The canonical references in `<{label} ["blake3:..." ...]>`.
pub(super) fn record_refs(value: &PackedValue, label: &'static str) -> Result<Vec<String>> {
    record_items(value, label)?.iter().map(|entry| required_ref(entry, label)).collect()
}

/// The strings in `<{label} ["..." ...]>`, unvalidated.
pub(super) fn record_texts(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    record_items(value, label)?.iter().map(|entry| required_text(entry, label)).collect()
}

/// The operations in `<{label} ["..." ...]>`: a non-empty set of valid, distinct operations.
pub(super) fn record_operations(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let operations = record_texts(value, label)?;
    validate_operations(&operations)?;
    Ok(operations)
}

/// The declared effects in `<effects [...]>`, in either the current or the legacy shape.
pub(super) fn declared_effects(value: &PackedValue) -> Result<Vec<DeclaredEffect>> {
    let entries = required_sequence_field(single_record_field(value, "effects")?, "declared effects")?;
    let effects = entries.iter().map(declared_effect).collect::<Result<Vec<_>>>()?;
    validate_declared_effects(&effects)?;
    Ok(effects)
}

fn declared_effect(value: &PackedValue) -> Result<DeclaredEffect> {
    let (fields, is_extended) = declared_effect_fields(value)?;
    let schemas = self::fields(&fields[2], "schemas", 2)?;
    let (resource_class, capability_refs, evidence_index) = if is_extended {
        let resource_class =
            record_text(&fields[3], crate::wire::RecordTag("resource-class"), "declared effect resource class")?;
        (resource_class, record_refs(&fields[4], "capability")?, DECLARED_EFFECT_EVIDENCE_INDEX)
    } else {
        (String::from(EFFECT_RESOURCE_CLASS_DEFAULT), Vec::new(), DECLARED_EFFECT_LEGACY_EVIDENCE_INDEX)
    };
    debug_assert!(evidence_index < fields.len());
    debug_assert_eq!(schemas.len(), 2);
    Ok(DeclaredEffect {
        effect_id: record_text(&fields[0], crate::wire::RecordTag("effect-id"), "declared effect id")?,
        operation: record_text(&fields[1], crate::wire::RecordTag("operation"), "declared effect operation")?,
        input_schema_ref: required_ref(&schemas[0], "declared effect input schema ref")?,
        output_schema_ref: required_ref(&schemas[1], "declared effect output schema ref")?,
        resource_class,
        capability_refs,
        evidence_refs: record_refs(&fields[evidence_index], "evidence")?,
    })
}

/// The fields of a `<declared-effect ...>` and whether it has the current six-field shape.
pub(super) fn declared_effect_fields(value: &PackedValue) -> Result<(&[PackedValue], bool)> {
    if let Some(fields) = value.symbol_record_fields("declared-effect", DECLARED_EFFECT_FIELD_COUNT) {
        return Ok((fields, true));
    }
    value
        .symbol_record_fields("declared-effect", DECLARED_EFFECT_LEGACY_FIELD_COUNT)
        .map(|fields| (fields, false))
        .ok_or(KernelError::Denied("expected declared effect record"))
}

/// The names of `<checks [<check name "pass"> ...]>`; any other status denies.
pub(super) fn passed_checks(value: &PackedValue) -> Result<Vec<String>> {
    let entries = required_sequence_field(single_record_field(value, "checks")?, "effect checks")?;
    entries
        .iter()
        .map(|entry| {
            let check = fields(entry, "check", 2)?;
            let name = required_text(&check[0], "effect check name")?;
            let status = required_text(&check[1], "effect check status")?;
            if status != "pass" {
                return Err(RecordError::CheckNotPassing { name, status }.into());
            }
            Ok(name)
        })
        .collect()
}

/// Denies a record whose checks lack each of `expected`, reporting the first missing one.
pub(super) fn require_checks(checks: &[String], expected: &[&'static str], holder: &'static str) -> Result<()> {
    let missing = expected.iter().copied().find(|check| !checks.iter().any(|name| name == check));
    match missing {
        Some(check) => Err(RecordError::MissingCheck { holder, check }.into()),
        None => Ok(()),
    }
}
