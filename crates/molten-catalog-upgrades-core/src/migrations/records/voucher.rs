//! Upgrade receipts: every session, task, rollback, pointer and cleanup decision is one canonical
//! `<upgrade-receipt-v1 ...>`.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A parsed upgrade receipt; `value` is the receipt as the caller holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub session_id: String,
    pub plan_ref: String,
    pub task_id: Option<String>,
    pub value: V,
}

impl<V> UpgradeReceipt<V> {
    /// The same receipt carrying `value`, its caller-side representation.
    pub fn with_value<W>(self, value: W) -> UpgradeReceipt<W> {
        UpgradeReceipt {
            receipt_ref: self.receipt_ref,
            operation: self.operation,
            decision: self.decision,
            session_id: self.session_id,
            plan_ref: self.plan_ref,
            task_id: self.task_id,
            value,
        }
    }
}

/// The fields of one receipt to build.
#[derive(Debug, Clone, Copy)]
pub struct UpgradeReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub session_id: &'a str,
    pub plan_ref: &'a str,
    pub task_id: Option<&'a str>,
    pub refs: &'a [String],
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn upgrade_receipt_value(input: &UpgradeReceiptValueInput<'_>) -> Result<PackedValue> {
    codec::require_non_empty(input.operation, codec::FieldLabel("upgrade receipt operation"))?;
    if input.decision != "pass" && input.decision != "deny" {
        return Err(KernelError::invalid_harness(format!("unsupported upgrade receipt decision {}", input.decision)));
    }
    codec::require_non_empty(input.session_id, codec::FieldLabel("upgrade receipt session id"))?;
    codec::validate_ref(input.plan_ref, molten_preserves_core::view::FieldLabel("upgrade receipt plan ref"))?;
    codec::REFS.validate_refs(input.refs, "upgrade receipt ref")?;
    Ok(record("upgrade-receipt-v1", vec![
        string(UPGRADE_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("session", vec![string(input.session_id), string(input.plan_ref)]),
        record("task", vec![optional_ref_value(input.task_id)]),
        record("refs", vec![refs_sequence(input.refs)]),
        record("diagnostics", vec![sequence(input.diagnostics.iter().map(string).collect())]),
        checks_value(input.checks),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_upgrade_receipt(value: &PackedValue) -> Result<UpgradeReceipt> {
    let fields = codec::top_record(value, "upgrade-receipt-v1", 8)?;
    codec::require_schema(
        &fields[0],
        UPGRADE_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("upgrade receipt"),
    )?;
    let session = codec::simple_record_fields(&fields[3], "session", 2)?;
    let task = codec::simple_record_fields(&fields[4], "task", 1)?;
    if codec::parse_checks(&fields[7])?.is_empty() {
        return Err(KernelError::invalid_harness("upgrade receipt missing checks"));
    }
    debug_assert_eq!(fields.len(), 8);
    debug_assert_eq!(session.len(), 2);
    Ok(UpgradeReceipt {
        receipt_ref: canonical_hash(value),
        operation: codec::record_string(&fields[1], "operation")?,
        decision: codec::record_string(&fields[2], "decision")?,
        session_id: codec::required_string(&session[0], "upgrade receipt session id")?,
        plan_ref: codec::REFS.required_ref(&session[1], "upgrade receipt plan ref")?,
        task_id: codec::parse_optional_string_value(&task[0])?,
        value: value.clone(),
    })
}

/// `(plan_ref, task_id)` key checked by [`receipt_completes_task`].
#[derive(Clone, Copy, Debug)]
pub struct PlanTaskKey<'a> {
    pub plan_ref: &'a str,
    pub task_id: &'a str,
}

/// Whether `receipt` completes `key.task_id` of the plan `key.plan_ref`: a passing receipt for
/// exactly that plan and task. Check labels never stand in for the decision.
pub fn receipt_completes_task(receipt: &UpgradeReceipt<impl Sized>, key: PlanTaskKey<'_>) -> bool {
    receipt.decision == "pass" && receipt.plan_ref == key.plan_ref && receipt.task_id.as_deref() == Some(key.task_id)
}
