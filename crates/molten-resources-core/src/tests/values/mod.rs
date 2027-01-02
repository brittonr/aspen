//! Tests of the value-producing kernels: grants and backpressure receipts, runtime limit
//! admission, and the record readers' refusals.

mod budgets;
mod decoding;
mod grants;

use super::support::*;
use crate::budgets::*;
use crate::grants::*;
use crate::refusal::*;

type PackedValue = molten_preserves_core::model::PackedValue;

fn sample_grant(kind: &str, amount: u64, expires_at: Option<u64>) -> Result<PackedValue> {
    resource_grant_value(&ResourceGrantInput {
        subject_ref: ref_for("subject"),
        scope: "scope".to_string(),
        kind: kind.to_string(),
        amount,
        rate: None,
        window: None,
        not_before: None,
        expires_at,
        parent_ref: None,
        revocation_refs: Vec::new(),
        policy_refs: vec![ref_for("policy")],
        evidence_refs: vec![ref_for("evidence")],
    })
}

struct TestConsume {
    amount: u64,
    logical_time: u64,
    is_revoked: bool,
}

fn consume(grant_value: &PackedValue, spec: TestConsume) -> ResourceDecision {
    consume_resource(&ConsumeInput {
        grant_value,
        prior_consumptions: &[],
        amount: spec.amount,
        logical_time: spec.logical_time,
        sequence: 0,
        is_revoked: spec.is_revoked,
    })
    .expect("consume")
}

/// Whether `value` holds a string equal to `needle` anywhere in its tree.
fn contains_string(value: &PackedValue, needle: &str) -> bool {
    assert!(!needle.is_empty());
    let mut stack = vec![value];
    while let Some(current) = stack.pop() {
        match current {
            PackedValue::String(text) if text == needle => return true,
            PackedValue::Record(record) => stack.extend(record.fields.iter()),
            PackedValue::Sequence(items) => stack.extend(items.iter()),
            PackedValue::String(_)
            | PackedValue::Boolean(_)
            | PackedValue::Double(_)
            | PackedValue::SignedInteger(_)
            | PackedValue::ByteString(_)
            | PackedValue::Symbol(_)
            | PackedValue::Set(_)
            | PackedValue::Dictionary(_)
            | PackedValue::Embedded(_) => {}
        }
    }
    assert!(stack.is_empty());
    false
}
