//! Per-kind field checks of a boundary schema.

use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use super::kinds::*;
use super::*;
use crate::extension::vocab::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// How a ref sequence is constrained beyond its items being content refs.
#[derive(Clone, Copy)]
struct RefRule {
    is_non_empty: bool,
    is_unique: bool,
}

const PLAIN_REFS: RefRule = RefRule {
    is_non_empty: false,
    is_unique: false,
};
const NON_EMPTY_REFS: RefRule = RefRule {
    is_non_empty: true,
    is_unique: false,
};
const DISTINCT_REFS: RefRule = RefRule {
    is_non_empty: true,
    is_unique: true,
};

pub(super) fn field(
    judge: &Judge,
    value: &PackedValue,
    label: molten_preserves_core::view::FieldLabel<'_>,
    kind: FieldKind,
    schema_id: &str,
) -> Result<()> {
    let label = label.as_str();
    debug_assert!(!label.is_empty());
    debug_assert!(!schema_id.is_empty());
    match kind {
        FieldKind::SchemaId => schema(judge, value, schema_id),
        FieldKind::ChecksRecord => checks(judge, judge.single(value, label)?, label),
        FieldKind::ConformanceRecord => conformance(judge, value, label),
        FieldKind::DecisionRecord => {
            let text = judge.text(judge.single(value, label)?, label)?;
            Decision::parse(text)
                .map(|_| ())
                .map_err(|error| judge.deny_nested(&format!("field {label} expected decision"), error.into()))
        }
        FieldKind::HostcallDescriptorsRecord => descriptors(judge, judge.single(value, label)?, label),
        FieldKind::NonEmptyRefSequenceRecord => refs(judge, value, label, NON_EMPTY_REFS),
        FieldKind::NonEmptyStringRecord => {
            if judge.text(judge.single(value, label)?, label)?.is_empty() {
                let schema_ref = &judge.schema_ref;
                return Err(judge.deny(&format!("field {label} requires a non-empty string using schema {schema_ref}")));
            }
            Ok(())
        }
        FieldKind::RefRecord => judge.content_ref(judge.single(value, label)?, label).map(|_| ()),
        FieldKind::RefSequenceRecord => refs(judge, value, label, PLAIN_REFS),
        FieldKind::StableIdRecord => stable_id(judge, value, label),
        FieldKind::StringSequenceRecord => strings(judge, value, label, false),
        FieldKind::UniqueStringSequenceRecord => strings(judge, value, label, true),
        FieldKind::U64Record => whole(judge, judge.single(value, label)?, label),
    }
}

fn schema(judge: &Judge, value: &PackedValue, expected: &str) -> Result<()> {
    let schema_ref = &judge.schema_ref;
    let actual = value
        .as_str()
        .ok_or_else(|| judge.deny(&format!("schema field must be a string for schema {schema_ref}")))?;
    if actual == expected {
        return Ok(());
    }
    Err(judge.deny(&format!("unsupported schema {actual} expected {expected} using schema {schema_ref}")))
}

fn stable_id(judge: &Judge, value: &PackedValue, label: &str) -> Result<()> {
    let text = judge.text(judge.single(value, label)?, label)?;
    validate_stable_id(text, molten_preserves_core::view::FieldLabel(label))
        .map_err(|error| judge.deny_nested(&format!("field {label} expected stable id"), error.into()))
}

fn whole(judge: &Judge, value: &PackedValue, label: &str) -> Result<()> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(judge.deny_field(molten_preserves_core::view::FieldLabel(label), "u64"));
    };
    if integer.to_u64().is_some() {
        return Ok(());
    }
    let decimal = molten_retention_core::codec::numbers::decimal(integer);
    let schema_ref = &judge.schema_ref;
    Err(judge.deny(&format!(
        "field {label} u64 out of range using schema {schema_ref}: The value {decimal} is out of range"
    )))
}

fn refs(judge: &Judge, value: &PackedValue, label: &str, rule: RefRule) -> Result<()> {
    let items = judge.items(judge.single(value, label)?, label)?;
    let schema_ref = &judge.schema_ref;
    if rule.is_non_empty && items.is_empty() {
        return Err(judge.deny(&format!("field {label} requires a non-empty ref sequence using schema {schema_ref}")));
    }
    let mut seen = alloc::collections::BTreeSet::new();
    for item in items {
        let reference = judge.content_ref(item, label)?;
        if rule.is_unique && !seen.insert(reference) {
            return Err(judge.deny(&format!("field {label} duplicate ref {reference} using schema {schema_ref}")));
        }
    }
    Ok(())
}

fn strings(judge: &Judge, value: &PackedValue, label: &str, is_unique: bool) -> Result<()> {
    let items = judge.items(judge.single(value, label)?, label)?;
    let mut seen = alloc::collections::BTreeSet::new();
    for item in items {
        let text = judge.text(item, label)?;
        if is_unique && !seen.insert(text) {
            let schema_ref = &judge.schema_ref;
            return Err(judge.deny(&format!("field {label} duplicate string {text} using schema {schema_ref}")));
        }
    }
    Ok(())
}

fn checks(judge: &Judge, value: &PackedValue, label: &str) -> Result<()> {
    let schema_ref = &judge.schema_ref;
    let mut seen = alloc::collections::BTreeSet::new();
    for item in judge.items(value, label)? {
        let Some([name, status]) = item.symbol_record_fields("check", 2) else {
            return Err(judge.deny_field(molten_preserves_core::view::FieldLabel(label), "<check string string>"));
        };
        let name = judge.text(name, "check name")?;
        let status = judge.text(status, "check status")?;
        if !seen.insert(name) {
            return Err(judge.deny(&format!("duplicate check {name} using schema {schema_ref}")));
        }
        CheckStatus::parse(status)
            .map_err(|error| judge.deny_nested("unsupported check status", KernelError::from(error)))?;
    }
    Ok(())
}

fn conformance(judge: &Judge, value: &PackedValue, label: &str) -> Result<()> {
    let Some([positive, negative, property]) = value.symbol_record_fields(label, 3) else {
        return Err(judge.deny_field(molten_preserves_core::view::FieldLabel(label), "conformance record"));
    };
    judge.content_ref(judge.single(positive, "positive")?, "positive")?;
    judge.content_ref(judge.single(negative, "negative")?, "negative")?;
    judge.content_ref(judge.single(property, "property")?, "property")?;
    Ok(())
}

fn descriptors(judge: &Judge, value: &PackedValue, label: &str) -> Result<()> {
    let mut seen = alloc::collections::BTreeSet::new();
    for item in judge.items(value, label)? {
        let identity = descriptor(judge, item)?;
        if !seen.insert(identity.clone()) {
            let schema_ref = &judge.schema_ref;
            return Err(judge.deny(&format!("duplicate hostcall descriptor {identity} using schema {schema_ref}")));
        }
    }
    Ok(())
}

/// Checks one `hostcall-descriptor` and returns its `operation:descriptor` identity.
fn descriptor(judge: &Judge, value: &PackedValue) -> Result<String> {
    let label = "hostcall-descriptor";
    let fields = value
        .symbol_record_fields(label, PLUGIN_HOSTCALL_DESCRIPTOR_ARITY)
        .ok_or_else(|| judge.deny_field(molten_preserves_core::view::FieldLabel(label), "hostcall descriptor"))?;
    let operation = judge.text(judge.single(&fields[0], "operation")?, "operation")?;
    OperationId::parse(operation)
        .map_err(|error| judge.deny_nested("hostcall operation expected operation id", error.into()))?;
    let descriptor_ref = judge.content_ref(judge.single(&fields[1], "descriptor")?, "descriptor")?;
    judge.content_ref(judge.single(&fields[2], "input-schema")?, "input-schema")?;
    judge.content_ref(judge.single(&fields[3], "output-schema")?, "output-schema")?;
    refs(judge, &fields[4], "authority", DISTINCT_REFS)?;
    refs(judge, &fields[5], "resource", DISTINCT_REFS)?;
    refs(judge, &fields[6], "effects", DISTINCT_REFS)?;
    let replay = judge.text(judge.single(&fields[7], "replay")?, "replay")?;
    ReplayClass::parse(replay).map_err(|error| judge.deny_nested("hostcall replay class unsupported", error.into()))?;
    refs(judge, &fields[8], "errors", DISTINCT_REFS)?;
    Ok(format!("{operation}:{descriptor_ref}"))
}
