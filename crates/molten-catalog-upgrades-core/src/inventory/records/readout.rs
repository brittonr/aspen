//! Catalog receipt parsing and the one-line operator summary of catalog artifacts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::inventory::fields::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The records the summary names by ref alone: label, arity, and summary prefix. The summary
/// arity 11 is the shell's: real summaries have 12 fields and fall through to the denial.
const NAMED_RECORDS: [(&str, u64, &str); 4] = [
    ("catalog-summary-v1", 11, "catalog summary"),
    ("catalog-view-v1", 7, "catalog view"),
    ("chunk-store-catalog-v1", 7, "chunk store catalog"),
    ("chunk-manifest-catalog-v1", 8, "chunk manifest catalog"),
];

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_receipt(value: &PackedValue) -> Result<Receipt> {
    let fields = value
        .symbol_record_fields("catalog-receipt-v1", 8)
        .ok_or_else(|| KernelError::invalid_harness("expected <catalog-receipt-v1 ...>"))?;
    require_schema(&fields[0], CATALOG_RECEIPT_SCHEMA, molten_preserves_core::view::FieldLabel("catalog receipt"))?;
    let checks = parse_checks(&fields[7], "catalog")?;
    require_check(&checks, "canonical-receipt", molten_preserves_core::view::FieldLabel("catalog receipt"))?;
    Ok(Receipt {
        receipt_ref: canonical_hash(value),
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        query_ref: record_ref(&fields[3], "query")?,
        result_ref: record_optional_ref(&fields[4], "result")?,
        refs: record_ref_sequence(&fields[5], "refs")?,
        diagnostics: record_string_sequence(&fields[6], "diagnostics")?,
        value: value.clone(),
    })
}

/// The one-line summary `catalog show` prints for a catalog receipt, result, view or chunk-store
/// record.
pub fn summary(value: &PackedValue) -> Result<String> {
    if let Ok(receipt) = parse_receipt(value) {
        return Ok(format!(
            "catalog receipt operation={} decision={} query={} result={}",
            receipt.operation,
            receipt.decision,
            receipt.query_ref,
            receipt.result_ref.as_deref().unwrap_or("<none>")
        ));
    }
    if let Some(fields) = value.symbol_record_fields("catalog-result-v1", 6) {
        return result_summary(value, fields);
    }
    NAMED_RECORDS
        .iter()
        .find(|(label, arity, _)| value.symbol_record_fields(label, *arity).is_some())
        .map(|(_, _, prefix)| format!("{prefix} ref={}", canonical_hash(value)))
        .ok_or_else(|| KernelError::invalid_harness("unsupported catalog artifact for show"))
}

fn result_summary(value: &PackedValue, fields: &[PackedValue]) -> Result<String> {
    require_schema(&fields[0], CATALOG_RESULT_SCHEMA, molten_preserves_core::view::FieldLabel("catalog result"))?;
    let items = simple_record(&fields[3], "results", 1)?;
    let count = required_sequence(&items[0], "catalog result items")?.len();
    Ok(format!("catalog result ref={} items={count}", canonical_hash(value)))
}
