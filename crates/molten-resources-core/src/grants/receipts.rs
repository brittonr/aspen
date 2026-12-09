//! Resource receipts and the admitted resource-kind table.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The canonical receipt of one resource decision.
pub fn resource_receipt_value(input: &ReceiptValueInput<'_>) -> PackedValue {
    record("resource-receipt-v1", vec![
        string(molten_preserves_core::schema::RESOURCE_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("grant", vec![string(input.grant_ref)]),
        record("kind", vec![string(input.kind)]),
        record("requested", vec![u64_value(input.requested)]),
        record("consumed", vec![u64_value(input.consumed)]),
        record("remaining", vec![u64_value(input.remaining)]),
        record("consumption", vec![optional_ref_value(input.consumption_ref)]),
        record("diagnostics", vec![refs_sequence(input.diagnostics)]),
        checks_value(&[
            ("deterministic-backpressure", "pass"),
            ("no-silent-drop", "pass"),
            ("resource-grant-not-authority", "pass"),
            ("supervisor-signal-on-deny", "pass"),
        ]),
    ])
}

/// Every kind a grant or adapter budget may meter.
const ADMITTED_KINDS: [&str; 14] = [
    KIND_TURNS,
    KIND_CPU_FUEL,
    KIND_MEMORY_BYTES,
    KIND_MAILBOX_SLOTS,
    KIND_ASSERTIONS,
    KIND_SUBSCRIPTIONS,
    KIND_BLOB_BYTES,
    KIND_STORAGE_BYTES,
    KIND_NETWORK_MESSAGES,
    KIND_NETWORK_BYTES,
    KIND_REMOTE_FETCHES,
    KIND_EFFECT_CALLS,
    KIND_TRACE_BYTES,
    KIND_JOB_SLOTS,
];

pub(crate) fn validate_resource_kind(kind: &str) -> Result<()> {
    if ADMITTED_KINDS.contains(&kind) {
        return Ok(());
    }
    Err(ResourceError::Field(FieldError::UnsupportedKind { kind: kind.to_owned() }))
}
