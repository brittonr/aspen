//! Field readers for signed receipts and keys, with the signed-receipt diagnostics.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Bound check input for admitting one more entry into a capped collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RoomBound<'a> {
    pub(super) current: usize,
    pub(super) maximum: usize,
    pub(super) label: &'a str,
}

/// Expected schema diagnostic context for signed-receipt envelopes and keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SchemaSpec<'a> {
    pub(super) field: &'a str,
    pub(super) what: &'a str,
    pub(super) expected: &'a str,
}

/// The string in `<label "...">`.
pub(super) fn required_record_string(
    value: &molten_preserves_core::model::PackedValue,
    target: molten_preserves_core::view::RecordField<'_>,
) -> Result<String> {
    let missing = format!("expected <{} ...>", target.record);
    let fields = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: target.record,
        arity: 1,
        missing: &missing,
    })?;
    crate::lineage::codec::fields::required_string(&fields[0], target.field)
}

pub(super) fn required_u64(value: &molten_preserves_core::model::PackedValue, field: &str) -> Result<u64> {
    let integer =
        crate::packed::integer(value).ok_or_else(|| KernelError::invalid(format!("expected u64 for {field}")))?;
    crate::packed::u64_in_range(integer).map_err(|_| KernelError::invalid(format!("u64 out of range for {field}")))
}

/// Admits one more value after `bound.current` held ones, refusing past `bound.maximum` with the
/// signed-receipt bound diagnostic.
pub(super) fn require_room(bound: RoomBound<'_>) -> Result<()> {
    let total = bound
        .current
        .checked_add(1)
        .ok_or_else(|| KernelError::invalid(format!("{} count overflow", bound.label)))?;
    if total > bound.maximum {
        return Err(KernelError::invalid(format!("{} count {total} exceeds bound {}", bound.label, bound.maximum)));
    }
    Ok(())
}

/// `<parents [ref ...]>`, at most [`MAX_SIGNED_RECEIPT_PARENTS`](super::MAX_SIGNED_RECEIPT_PARENTS)
/// of them.
pub(super) fn parent_refs(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<String>> {
    let parents_record = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: "parents",
        arity: 1,
        missing: "signed receipt missing parents record",
    })?;
    let parent_values = crate::packed::items(&parents_record[0])
        .ok_or_else(|| KernelError::invalid("signed receipt parents must be a sequence"))?;
    if parent_values.len() > super::MAX_SIGNED_RECEIPT_PARENTS {
        return Err(KernelError::invalid("signed receipt parent ref count exceeds bound"));
    }
    let mut parents = Vec::with_capacity(parent_values.len());
    for parent in parent_values {
        let parent = crate::lineage::codec::fields::required_string(parent, "signed receipt parent ref")?;
        require_room(RoomBound {
            current: parents.len(),
            maximum: super::MAX_SIGNED_RECEIPT_PARENTS,
            label: "signed receipt parent refs",
        })?;
        parents.push(parent);
    }
    debug_assert_eq!(parents.len(), parent_values.len());
    debug_assert!(parents.len() <= super::MAX_SIGNED_RECEIPT_PARENTS);
    Ok(parents)
}

/// `<checks [<check name status> ...]>` as `(name, status)` pairs.
pub(super) fn parse_signed_checks(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<(String, String)>> {
    let checks_record = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: "checks",
        arity: 1,
        missing: "signed receipt missing checks record",
    })?;
    let check_values = crate::packed::items(&checks_record[0])
        .ok_or_else(|| KernelError::invalid("signed receipt checks must be a sequence"))?;
    let mut checks = Vec::with_capacity(check_values.len());
    for check in check_values {
        let fields = crate::lineage::codec::fields::record(check, crate::lineage::codec::fields::RecordShape {
            label: "check",
            arity: 2,
            missing: "expected signed receipt check record",
        })?;
        let pair = (
            crate::lineage::codec::fields::required_string(&fields[0], "signed receipt check name")?,
            crate::lineage::codec::fields::required_string(&fields[1], "signed receipt check status")?,
        );
        require_room(RoomBound {
            current: checks.len(),
            maximum: super::MAX_SIGNED_RECEIPT_PARENTS,
            label: "signed receipt checks",
        })?;
        checks.push(pair);
    }
    debug_assert_eq!(checks.len(), check_values.len());
    debug_assert!(checks.len() <= super::MAX_SIGNED_RECEIPT_PARENTS);
    Ok(checks)
}

pub(super) fn require_signed_check(checks: &[(String, String)], name: &str) -> Result<()> {
    if checks.iter().any(|(check_name, status)| check_name == name && status == "pass") {
        Ok(())
    } else {
        Err(KernelError::invalid(format!("signed receipt missing pass check {name}")))
    }
}

/// Requires a schema string, refusing with `unsupported {what} schema {schema}; expected
/// {expected}`.
pub(super) fn require_schema(value: &molten_preserves_core::model::PackedValue, spec: SchemaSpec<'_>) -> Result<()> {
    let schema = crate::lineage::codec::fields::required_string(value, spec.field)?;
    if schema == spec.expected {
        Ok(())
    } else {
        Err(KernelError::invalid(format!(
            "unsupported {} schema {schema}; expected {}",
            spec.what, spec.expected
        )))
    }
}
