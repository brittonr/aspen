//! Agent request arguments: `<label value>` records read by label.

use molten_preserves_core::bounded::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::inventory::console::*;
use crate::inventory::fields::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Builds the filter an argument value names.
type FilterOf = fn(String) -> Filter;

/// Every filter kind, in the order the console reads them, with its argument label.
const FILTER_ARGS: [(&str, FilterOf); 16] = [
    ("ref", Filter::Ref),
    ("kind", Filter::ArtifactKind),
    ("ledger-kind", Filter::LedgerKind),
    ("schema-ref", Filter::SchemaRef),
    ("structural-fingerprint", Filter::StructuralFingerprint),
    ("effect-ref", Filter::EffectRef),
    ("policy-ref", Filter::PolicyRef),
    ("capability-ref", Filter::CapabilityRef),
    ("evidence-ref", Filter::EvidenceRef),
    ("dependency-ref", Filter::DependencyRef),
    ("dependent-ref", Filter::DependentRef),
    ("receipt-operation", Filter::ReceiptOperation),
    ("receipt-decision", Filter::ReceiptDecision),
    ("transcript-status", Filter::TranscriptStatus),
    ("upgrade-status", Filter::UpgradeStatus),
    ("text", Filter::Text),
];

fn arg_field<'a>(arg: &'a PackedValue, label: &str) -> Option<&'a PackedValue> {
    arg.symbol_record_fields(label, 1).map(|fields| &fields[0])
}

/// The first string `<label "...">`.
pub fn optional_arg_string(args: &[PackedValue], label: &str) -> Option<String> {
    args.iter().find_map(|arg| arg_field(arg, label).and_then(PackedValue::as_str).map(str::to_string))
}

pub fn required_arg_string(args: &[PackedValue], label: &str) -> Result<String> {
    optional_arg_string(args, label)
        .ok_or_else(|| KernelError::invalid_harness(format!("catalog MCP request missing required arg <{label} ...>")))
}

/// Every `<label "...">`, in order; a non-string value under `label` is denied.
pub fn arg_strings(args: &[PackedValue], label: &str) -> Result<Vec<String>> {
    molten_preserves_core::bounded::ensure_count_at_most(args.len(), MAX_ARGS, "catalog MCP args")?;
    let mut values = Vec::new();
    for field in args.iter().filter_map(|arg| arg_field(arg, label)) {
        let value = required_string(field, label)?;
        molten_preserves_core::bounded::push(&mut values, value, MAX_ARGS, "catalog MCP arg strings")?;
    }
    Ok(values)
}

pub fn arg_bool(args: &[PackedValue], label: &str, default: bool) -> Result<bool> {
    let Some(field) = args.iter().find_map(|arg| arg_field(arg, label)) else {
        return Ok(default);
    };
    match field {
        PackedValue::Boolean(value) => Ok(*value),
        PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => {
            Err(KernelError::invalid_harness(format!("catalog MCP arg {label} must be bool")))
        }
    }
}

/// The first `<label n>`, `None` when the arguments name none.
pub fn arg_u64(args: &[PackedValue], label: &str) -> Result<Option<u64>> {
    let Some(field) = args.iter().find_map(|arg| arg_field(arg, label)) else {
        return Ok(None);
    };
    let PackedValue::SignedInteger(integer) = field else {
        return Err(KernelError::invalid_harness(format!("catalog MCP arg {label} must be u64")));
    };
    let value = integer.to_u64().ok_or_else(|| {
        let decimal = crate::migrations::decimal(integer);
        KernelError::invalid_harness(format!(
            "catalog MCP arg {label} is out of range: The value {decimal} is out of range"
        ))
    })?;
    Ok(Some(value))
}

pub fn visibility_from_args(args: &[PackedValue]) -> Result<VisibilityInput> {
    Ok(VisibilityInput {
        policy_refs: arg_strings(args, "policy-ref")?,
        capability_refs: arg_strings(args, "capability-ref")?,
        hidden_refs: arg_strings(args, "hidden-ref")?,
        redaction_profile_ref: optional_arg_string(args, "redaction-profile-ref"),
    })
}

/// The filters the arguments name, by kind in [`FILTER_ARGS`] order.
pub fn filters_from_args(args: &[PackedValue]) -> Result<Vec<Filter>> {
    let mut filters = Vec::new();
    for (label, convert) in FILTER_ARGS {
        for value in arg_strings(args, label)? {
            push_filter(&mut filters, convert(value))?;
        }
    }
    Ok(filters)
}

pub fn push_filter(filters: &mut impl VecSink<Filter>, filter: Filter) -> Result<()> {
    Ok(molten_preserves_core::bounded::push(filters, filter, MAX_FILTERS, "catalog MCP filters")?)
}

/// `Text({prefix}:{value})` when the argument `arg_name` is present.
pub fn push_optional_text_filter(
    filters: &mut impl VecSink<Filter>,
    args: &[PackedValue],
    arg_name: molten_preserves_core::view::FieldLabel<'_>,
    prefix: &str,
) -> Result<()> {
    match optional_arg_string(args, arg_name.as_str()) {
        Some(value) => push_filter(filters, Filter::Text(format!("{prefix}:{value}"))),
        None => Ok(()),
    }
}
