//! Field readers for canonical job records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type PackedValue = molten_preserves_core::model::PackedValue;
pub(crate) use molten_preserves_core::codec::*;
pub(crate) use molten_preserves_core::view::*;

use super::guards::*;
use crate::denial::*;
use crate::limits::*;

/// The fields of a top-level `<label ...>` record, refused as `expected <label ...>`.
pub(crate) fn top_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    value
        .symbol_record_fields(label, arity)
        .ok_or_else(|| WorkflowError::rejected(format!("expected <{label} ...>")))
}

pub(crate) fn required_sequence<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue]> {
    match value {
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
        | PackedValue::Embedded(_) => Err(WorkflowError::rejected(format!("expected sequence for {field}"))),
    }
}

pub(crate) fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| WorkflowError::rejected(format!("expected string for {field}")))
}

pub(crate) fn required_ref(value: &PackedValue, field: &str) -> Result<String> {
    Ok(REFS.required_ref(value, field)?)
}

/// The single field of `<label field>`.
pub(crate) fn record_field<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    Ok(molten_preserves_core::view::single_record_field(value, label)?)
}

/// The value inside `<label value>`.
pub(crate) fn record_inner(value: &PackedValue, label: &str) -> Result<PackedValue> {
    record_field(value, label).cloned()
}

pub(crate) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(record_field(value, label)?, label)
}

pub(crate) fn record_ref(value: &PackedValue, label: &str) -> Result<String> {
    required_ref(record_field(value, label)?, label)
}

pub(crate) fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    parse_optional_ref_value(record_field(value, label)?)
}

pub(crate) fn record_optional_string(value: &PackedValue, label: &str) -> Result<Option<String>> {
    parse_optional_string_value(record_field(value, label)?)
}

pub(crate) fn record_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    parse_ref_sequence_value(record_field(value, label)?, label)
}

/// The validated node ids of `<label [id ...]>`.
pub(crate) fn record_node_id_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(record_field(value, label)?, label)?;
    ensure_count_at_most(items.len(), MAX_JOB_NODES, label)?;
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        let id = required_string(item, label)?;
        validate_node_id(&id)?;
        push_bounded(&mut ids, id, MAX_JOB_NODES, label)?;
    }
    Ok(ids)
}

pub(crate) fn record_string_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(record_field(value, label)?, label)?;
    ensure_count_at_most(items.len(), MAX_JOB_REFS, label)?;
    let mut strings = Vec::with_capacity(items.len());
    for item in items {
        push_bounded(&mut strings, required_string(item, label)?, MAX_JOB_REFS, label)?;
    }
    Ok(strings)
}

/// The port names of `<label [<port name schema> ...]>`.
pub(crate) fn record_port_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(record_field(value, label)?, label)?;
    ensure_count_at_most(items.len(), MAX_JOB_PORTS, label)?;
    let mut ports = Vec::with_capacity(items.len());
    for item in items {
        let fields = simple_record_fields(item, "port", 2)?;
        let name = required_string(&fields[0], "port name")?;
        validate_non_empty(&name, molten_preserves_core::view::FieldLabel("port name"))?;
        push_bounded(&mut ports, name, MAX_JOB_PORTS, label)?;
    }
    Ok(ports)
}

pub(crate) fn parse_ref_sequence_value(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(value, label)?;
    ensure_count_at_most(items.len(), MAX_JOB_REFS, label)?;
    let mut refs = Vec::with_capacity(items.len());
    for item in items {
        push_bounded(&mut refs, required_ref(item, label)?, MAX_JOB_REFS, label)?;
    }
    Ok(refs)
}

/// The items of `<label [...]>`, bounded as refs.
pub(crate) fn record_sequence_values(value: &PackedValue, label: &str) -> Result<Vec<PackedValue>> {
    let items = required_sequence(record_field(value, label)?, label)?;
    ensure_count_at_most(items.len(), MAX_JOB_REFS, label)?;
    let mut values = Vec::with_capacity(items.len());
    extend_cloned_bounded(&mut values, items, MAX_JOB_REFS, label)?;
    Ok(values)
}

/// `<none>`, `<some "blake3:...">`, or a bare canonical ref.
pub(crate) fn parse_optional_ref_value(value: &PackedValue) -> Result<Option<String>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    if let Some([inner]) = value.symbol_record_fields("some", 1) {
        return required_ref(inner, "optional ref").map(Some);
    }
    required_ref(value, "optional ref").map(Some)
}

/// `<none>`, `<some "...">`, or a bare string.
pub(crate) fn parse_optional_string_value(value: &PackedValue) -> Result<Option<String>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    if let Some([inner]) = value.symbol_record_fields("some", 1) {
        return required_string(inner, "optional string").map(Some);
    }
    required_string(value, "optional string").map(Some)
}

/// The check names of `<checks [<check name status> ...]>`; every status is `pass` or `fail`.
pub(crate) fn parse_checks(value: &PackedValue) -> Result<Vec<String>> {
    let items = required_sequence(record_field(value, "checks")?, "checks")?;
    ensure_count_at_most(items.len(), MAX_JOB_CHECKS, "checks")?;
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let check = simple_record_fields(item, "check", 2)?;
        let name = required_string(&check[0], "check name")?;
        let status = required_string(&check[1], "check status")?;
        if status != "pass" && status != "fail" {
            return Err(WorkflowError::rejected(format!("job check {name} has status {status}")));
        }
        parsed.push(name);
    }
    Ok(parsed)
}

pub(crate) fn require_schema(
    value: &PackedValue,
    expected: &str,
    context: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let context = context.as_str();
    let actual = required_string(value, context)?;
    if actual == expected {
        return Ok(());
    }
    Err(WorkflowError::rejected(format!("unsupported {context} schema {actual}; expected {expected}")))
}

/// The `(stage, receipt)` pairs of `<label [<stage id "blake3:..."> ...]>`.
pub(crate) fn record_stage_receipt_sequence(value: &PackedValue, label: &str) -> Result<Vec<(String, String)>> {
    let items = required_sequence(record_field(value, label)?, label)?;
    ensure_count_at_most(items.len(), MAX_JOB_NODES, label)?;
    let mut stage_receipts = Vec::with_capacity(items.len());
    for item in items {
        let stage = simple_record_fields(item, "stage", 2)?;
        let stage_id = required_string(&stage[0], "job worker stage id")?;
        validate_node_id(&stage_id)?;
        let receipt_ref = required_ref(&stage[1], "job worker stage receipt ref")?;
        push_bounded(&mut stage_receipts, (stage_id, receipt_ref), MAX_JOB_NODES, label)?;
    }
    Ok(stage_receipts)
}
