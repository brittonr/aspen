//! Field readers for signed receipts and keys, with the signed-receipt diagnostics.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The string in `<label "...">`.
pub(super) fn required_record_string(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
    field: &str,
) -> Result<String> {
    let fields = crate::lineage::codec::fields::record(value, label, 1, &format!("expected <{label} ...>"))?;
    crate::lineage::codec::fields::required_string(&fields[0], field)
}

pub(super) fn required_u64(value: &molten_preserves_core::model::PackedValue, field: &str) -> Result<u64> {
    let integer =
        crate::packed::integer(value).ok_or_else(|| EvidenceError::invalid(format!("expected u64 for {field}")))?;
    crate::packed::u64_in_range(integer).map_err(|_| EvidenceError::invalid(format!("u64 out of range for {field}")))
}

/// Admits one more value after `current` held ones, refusing past `maximum` with the signed-receipt
/// bound diagnostic.
pub(super) fn require_room(current: usize, maximum: usize, label: &str) -> Result<()> {
    let total = current.checked_add(1).ok_or_else(|| EvidenceError::invalid(format!("{label} count overflow")))?;
    if total > maximum {
        return Err(EvidenceError::invalid(format!("{label} count {total} exceeds bound {maximum}")));
    }
    Ok(())
}

/// `<parents [ref ...]>`, at most [`MAX_SIGNED_RECEIPT_PARENTS`](super::MAX_SIGNED_RECEIPT_PARENTS)
/// of them.
pub(super) fn parent_refs(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<String>> {
    let parents_record =
        crate::lineage::codec::fields::record(value, "parents", 1, "signed receipt missing parents record")?;
    let parent_values = crate::packed::items(&parents_record[0])
        .ok_or_else(|| EvidenceError::invalid("signed receipt parents must be a sequence"))?;
    if parent_values.len() > super::MAX_SIGNED_RECEIPT_PARENTS {
        return Err(EvidenceError::invalid("signed receipt parent ref count exceeds bound"));
    }
    let mut parents = Vec::with_capacity(parent_values.len());
    for parent in parent_values {
        let parent = crate::lineage::codec::fields::required_string(parent, "signed receipt parent ref")?;
        require_room(parents.len(), super::MAX_SIGNED_RECEIPT_PARENTS, "signed receipt parent refs")?;
        parents.push(parent);
    }
    Ok(parents)
}

/// `<checks [<check name status> ...]>` as `(name, status)` pairs.
pub(super) fn parse_signed_checks(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<(String, String)>> {
    let checks_record =
        crate::lineage::codec::fields::record(value, "checks", 1, "signed receipt missing checks record")?;
    let check_values = crate::packed::items(&checks_record[0])
        .ok_or_else(|| EvidenceError::invalid("signed receipt checks must be a sequence"))?;
    let mut checks = Vec::with_capacity(check_values.len());
    for check in check_values {
        let fields = crate::lineage::codec::fields::record(check, "check", 2, "expected signed receipt check record")?;
        let pair = (
            crate::lineage::codec::fields::required_string(&fields[0], "signed receipt check name")?,
            crate::lineage::codec::fields::required_string(&fields[1], "signed receipt check status")?,
        );
        require_room(checks.len(), super::MAX_SIGNED_RECEIPT_PARENTS, "signed receipt checks")?;
        checks.push(pair);
    }
    Ok(checks)
}

pub(super) fn require_signed_check(checks: &[(String, String)], name: &str) -> Result<()> {
    if checks.iter().any(|(check_name, status)| check_name == name && status == "pass") {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("signed receipt missing pass check {name}")))
    }
}

/// Requires a schema string, refusing with `unsupported {what} schema {schema}; expected
/// {expected}`.
pub(super) fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    field: &str,
    what: &str,
    expected: &str,
) -> Result<()> {
    let schema = crate::lineage::codec::fields::required_string(value, field)?;
    if schema == expected {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("unsupported {what} schema {schema}; expected {expected}")))
    }
}
