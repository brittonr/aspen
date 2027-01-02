//! Field readers for chain artifacts, with the chain diagnostics.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Expected `<label ...>` record shape and missing-record diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordShape<'a> {
    pub(crate) label: &'a str,
    pub(crate) arity: u64,
    pub(crate) missing: &'a str,
}

/// The fields of `<label ...>`, or `missing` as the refusal.
pub(crate) fn record<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    shape: RecordShape<'_>,
) -> Result<&'a [molten_preserves_core::model::PackedValue]> {
    crate::packed::fields(value, shape.label, shape.arity).ok_or_else(|| KernelError::invalid(shape.missing))
}

pub(crate) fn required_string(value: &molten_preserves_core::model::PackedValue, field: &str) -> Result<String> {
    Ok(molten_preserves_core::view::required_string_field(value, field)?)
}

fn required_u64(value: &molten_preserves_core::model::PackedValue, field: &str) -> Result<u64> {
    let integer =
        crate::packed::integer(value).ok_or_else(|| KernelError::invalid(format!("expected u64 for {field}")))?;
    crate::packed::u64_in_range(integer)
        .map_err(|detail| KernelError::invalid(format!("u64 out of range for {field}: {detail}")))
}

fn single<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &str,
    missing: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<&'a molten_preserves_core::model::PackedValue> {
    Ok(&record(value, RecordShape {
        label,
        arity: 1,
        missing: missing.as_str(),
    })?[0])
}

/// The string in `<label "...">`.
pub(crate) fn record_string(
    value: &molten_preserves_core::model::PackedValue,
    target: molten_preserves_core::view::RecordField<'_>,
) -> Result<String> {
    let missing = format!("expected <{} ...> for {}", target.record, target.field);
    let inner = single(value, target.record, molten_preserves_core::view::FieldLabel(&missing))?;
    required_string(inner, target.field)
}

/// The `u64` in `<label n>`.
pub(super) fn record_u64(
    value: &molten_preserves_core::model::PackedValue,
    target: molten_preserves_core::view::RecordField<'_>,
) -> Result<u64> {
    let missing = format!("expected <{} ...> for {}", target.record, target.field);
    let inner = single(value, target.record, molten_preserves_core::view::FieldLabel(&missing))?;
    required_u64(inner, target.field)
}

/// `<label <none>>` or `<label <some "...">>`.
pub(crate) fn record_optional_ref(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<Option<String>> {
    let missing = format!("expected <{label} ...> optional ref");
    let inner = single(value, label, molten_preserves_core::view::FieldLabel(&missing))?;
    optional_ref(
        inner,
        molten_preserves_core::view::FieldLabel(label),
        &format!("expected <some ref> or <none> for {label}"),
    )
}

/// `<none>` or `<some "...">`, refusing any other shape with `shape_error`.
pub(crate) fn optional_ref(
    value: &molten_preserves_core::model::PackedValue,
    field: molten_preserves_core::view::FieldLabel<'_>,
    shape_error: &str,
) -> Result<Option<String>> {
    if crate::packed::fields(value, "none", 0).is_some() {
        return Ok(None);
    }
    match crate::packed::fields(value, "some", 1) {
        Some(some) => required_string(&some[0], field.as_str()).map(Some),
        None => Err(KernelError::invalid(shape_error)),
    }
}

/// The strings in `<label [...]>`.
pub(crate) fn record_ref_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<Vec<String>> {
    let missing = format!("expected <{label} ...> ref sequence");
    let inner = single(value, label, molten_preserves_core::view::FieldLabel(&missing))?;
    let items =
        crate::packed::items(inner).ok_or_else(|| KernelError::invalid(format!("expected sequence for {label}")))?;
    items.iter().map(|item| required_string(item, label)).collect()
}

/// Requires a schema string, refusing with `unsupported {field} {actual}; expected {expected}`.
pub(crate) fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    expected: &str,
    field: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let actual = required_string(value, field.as_str())?;
    if actual == expected {
        Ok(())
    } else {
        Err(KernelError::invalid(format!("unsupported {} {actual}; expected {expected}", field.as_str())))
    }
}

pub(super) fn parse_context_refs(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<ChainContextRef>> {
    let context = record(value, RecordShape {
        label: "context",
        arity: 1,
        missing: "chain link missing context record",
    })?;
    let items = crate::packed::items(&context[0])
        .ok_or_else(|| KernelError::invalid("chain link context must be a sequence"))?;
    let refs: Vec<ChainContextRef> = items
        .iter()
        .map(|item| {
            let context_ref = record(item, RecordShape {
                label: "ref",
                arity: 2,
                missing: "chain context item must be <ref label artifact-ref>",
            })?;
            Ok(ChainContextRef {
                label: required_string(&context_ref[0], "context ref label")?,
                artifact_ref: required_string(&context_ref[1], "context artifact ref")?,
            })
        })
        .collect::<Result<_>>()?;
    debug_assert_eq!(refs.len(), items.len());
    debug_assert_eq!(context.len(), 1);
    Ok(refs)
}

pub(super) fn parse_producer(value: &molten_preserves_core::model::PackedValue) -> Result<ChainProducer> {
    let producer = record(value, RecordShape {
        label: "producer",
        arity: 2,
        missing: "chain link missing producer record",
    })?;
    Ok(ChainProducer {
        id: record_string(&producer[0], molten_preserves_core::view::RecordField {
            record: "id",
            field: "producer id",
        })?,
        key_ref: record_string(&producer[1], molten_preserves_core::view::RecordField {
            record: "key",
            field: "producer key ref",
        })?,
    })
}

pub(super) fn parse_trellis(value: &molten_preserves_core::model::PackedValue) -> Result<ChainTrellisRecord> {
    let trellis = record(value, RecordShape {
        label: "trellis",
        arity: 3,
        missing: "chain link missing trellis record",
    })?;
    let parsed = ChainTrellisRecord {
        predicate: record_string(&trellis[0], molten_preserves_core::view::RecordField {
            record: "predicate",
            field: "trellis predicate",
        })?,
        input_ref: record_string(&trellis[1], molten_preserves_core::view::RecordField {
            record: "input",
            field: "trellis predicate input ref",
        })?,
        decision: record_string(&trellis[2], molten_preserves_core::view::RecordField {
            record: "decision",
            field: "trellis decision",
        })?,
    };
    debug_assert_eq!(trellis.len(), 3);
    debug_assert!(!parsed.predicate.is_empty());
    Ok(parsed)
}

pub(super) fn parse_checks(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<ChainCheck>> {
    let checks = record(value, RecordShape {
        label: "checks",
        arity: 1,
        missing: "chain link missing checks record",
    })?;
    let items =
        crate::packed::items(&checks[0]).ok_or_else(|| KernelError::invalid("chain link checks must be a sequence"))?;
    let parsed: Vec<ChainCheck> = items
        .iter()
        .map(|item| {
            let check = record(item, RecordShape {
                label: "check",
                arity: 2,
                missing: "chain check item must be <check name decision>",
            })?;
            Ok(ChainCheck {
                name: required_string(&check[0], "check name")?,
                decision: required_string(&check[1], "check decision")?,
            })
        })
        .collect::<Result<_>>()?;
    debug_assert_eq!(parsed.len(), items.len());
    debug_assert_eq!(checks.len(), 1);
    Ok(parsed)
}
