//! Field readers over registry records, rendering the pre-extraction parser denials.
//!
//! A record field is `<label value>`; sequences, refs, optional refs and checks nest inside one.

/// The fields of `<label ...>` with exactly `arity` fields.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) fn record_fields<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &'static str,
    arity: u64,
) -> super::denial::Result<&'a [molten_preserves_core::model::PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or(super::denial::RegistryError::RecordShape { label })
}

/// The fields of `<label ...>`, denied with the fixed `message` when the shape differs.
pub(crate) fn record_fields_or<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: super::screening::RegistryLabel,
    arity: u64,
    message: &'static str,
) -> super::denial::Result<&'a [molten_preserves_core::model::PackedValue]> {
    value.symbol_record_fields(label.0, arity).ok_or(super::denial::RegistryError::Denied(message))
}

fn single_field<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<&'a molten_preserves_core::model::PackedValue> {
    let [field] = record_fields(value, label, 1)? else {
        return Err(super::denial::RegistryError::RecordShape { label });
    };
    Ok(field)
}

pub(crate) fn record_string(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<String> {
    required_string(single_field(value, label)?, label)
}

pub(crate) fn record_ref(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<String> {
    let reference = record_string(value, label)?;
    super::screening::require_ref(&reference, crate::roster::screening::RegistryLabel(label))?;
    Ok(reference)
}

pub(crate) fn record_optional_ref(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<Option<String>> {
    parse_optional_ref_value(single_field(value, label)?)
}

/// The value inside `<label value>`.
pub(crate) fn record_value(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    single_field(value, label).cloned()
}

pub(crate) fn record_u64(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<u64> {
    required_u64(single_field(value, label)?, label)
}

pub(crate) fn record_bool(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<bool> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match single_field(value, label)? {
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
        | PackedValue::Embedded(_) => Err(super::denial::RegistryError::ExpectedBool { field: label }),
    }
}

/// `<none>`, `<some "blake3:...">`, or a bare ref string.
pub(crate) fn parse_optional_ref_value(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<Option<String>> {
    const FIELD: &str = "optional raft ref";
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    if let Some([inner]) = value.symbol_record_fields("some", 1) {
        return required_ref(inner, FIELD).map(Some);
    }
    required_ref(value, FIELD).map(Some)
}

pub(crate) fn parse_ref_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_REFS,
        },
        label,
    )?;
    values.iter().map(|item| required_ref(item, label)).collect()
}

pub(crate) fn parse_string_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_REFS,
        },
        label,
    )?;
    values.iter().map(|item| required_string(item, label)).collect()
}

/// The items of `<label [...]>`.
pub(crate) fn field_sequence<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::denial::Result<&'a [molten_preserves_core::model::PackedValue]> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match single_field(value, label)? {
        PackedValue::Sequence(items) => Ok(items),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(super::denial::RegistryError::ExpectedSequence { field: label }),
    }
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub(crate) fn parse_checks(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<Vec<(String, String)>> {
    let values = field_sequence(value, "checks")?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_COMMANDS,
        },
        "raft checks",
    )?;
    values.iter().map(parse_check).collect()
}

fn parse_check(check: &molten_preserves_core::model::PackedValue) -> super::denial::Result<(String, String)> {
    let [name, status] =
        record_fields_or(check, crate::roster::screening::RegistryLabel("check"), 2, "expected raft check")?
    else {
        return Err(super::denial::RegistryError::Denied("expected raft check"));
    };
    Ok((required_string(name, "check name")?, required_string(status, "check status")?))
}

pub(crate) fn require_check(
    checks: &[(String, String)],
    name: &'static str,
    context: super::screening::RegistryLabel,
) -> super::denial::Result<()> {
    if checks.iter().any(|(check, status)| check == name && status == "pass") {
        return Ok(());
    }
    Err(super::denial::RegistryError::MissingCheck {
        context: context.0,
        name,
    })
}

pub(crate) fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    expected: &'static str,
    field: super::screening::RegistryLabel,
) -> super::denial::Result<()> {
    let actual = required_string(value, field.0)?;
    if actual == expected {
        return Ok(());
    }
    Err(super::denial::RegistryError::SchemaMismatch {
        field: field.0,
        expected,
        actual,
    })
}

pub(crate) fn required_ref(
    value: &molten_preserves_core::model::PackedValue,
    field: &'static str,
) -> super::denial::Result<String> {
    let reference = required_string(value, field)?;
    super::screening::require_ref(&reference, crate::roster::screening::RegistryLabel(field))?;
    Ok(reference)
}

pub(crate) fn required_string(
    value: &molten_preserves_core::model::PackedValue,
    field: &'static str,
) -> super::denial::Result<String> {
    value.as_str().map(str::to_owned).ok_or(super::denial::RegistryError::ExpectedString { field })
}

pub(crate) fn required_u64(
    value: &molten_preserves_core::model::PackedValue,
    field: &'static str,
) -> super::denial::Result<u64> {
    crate::packed::as_u64(value)
        .ok_or(super::denial::RegistryError::ExpectedU64 { field })?
        .map_err(|issue| super::denial::RegistryError::U64OutOfRange { field, issue })
}

pub(crate) struct ReceiptEnvelopeSpec {
    pub(crate) label: &'static str,
    pub(crate) arity: u64,
    pub(crate) shape_error: &'static str,
    pub(crate) schema: &'static str,
    pub(crate) schema_field: &'static str,
    pub(crate) checks_index: usize,
    pub(crate) required_check: &'static str,
    pub(crate) check_context: &'static str,
    pub(crate) diagnostics_index: usize,
}

pub(crate) struct ParsedReceiptEnvelope<T> {
    pub(crate) receipt_ref: String,
    pub(crate) decision: String,
    pub(crate) extra: T,
    pub(crate) diagnostics: Vec<String>,
    pub(crate) value: molten_preserves_core::model::PackedValue,
}

pub(crate) fn parse_receipt_envelope<T>(
    value: &molten_preserves_core::model::PackedValue,
    spec: &ReceiptEnvelopeSpec,
    parse_extra: impl FnOnce(&[molten_preserves_core::model::PackedValue]) -> super::denial::Result<T>,
) -> super::denial::Result<ParsedReceiptEnvelope<T>> {
    let fields =
        record_fields_or(value, crate::roster::screening::RegistryLabel(spec.label), spec.arity, spec.shape_error)?;
    require_schema(&fields[0], spec.schema, crate::roster::screening::RegistryLabel(spec.schema_field))?;
    require_check(
        &parse_checks(&fields[spec.checks_index])?,
        spec.required_check,
        crate::roster::screening::RegistryLabel(spec.check_context),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    let extra = parse_extra(fields)?;
    let diagnostics = parse_string_sequence(&fields[spec.diagnostics_index], "diagnostics")?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(spec.arity));
    debug_assert!(!spec.label.is_empty());
    Ok(ParsedReceiptEnvelope {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        extra,
        diagnostics,
        value: value.clone(),
    })
}
