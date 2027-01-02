//! Peer kernel tests: behavior moved from the `molten` peer shell, negative cases, and canonical
//! refs pinned against the pre-extraction shell.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod accord;
mod lifecycle;
mod onboarding;
mod pinned;
mod roles;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

/// A canonical content ref derived from `label`.
fn ref_for(label: &str) -> String {
    canonical_hash(&record("peer-parity-ref", vec![string(label)]))
}

/// Whether any string inside `value` contains `needle`.
fn contains_text(value: &PackedValue, needle: &str) -> bool {
    assert!(!needle.is_empty());
    let mut stack = vec![value];
    while let Some(current) = stack.pop() {
        match current {
            PackedValue::String(text) if text.contains(needle) => return true,
            PackedValue::Record(inner) => stack.extend(inner.fields.iter()),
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

#[octet::sealed_enum]
enum ReplaceFrame<'a> {
    Visit(&'a PackedValue),
    Record { label: &'a PackedValue, count: usize },
    Sequence { count: usize },
}

/// `value` with its first (pre-order) subtree equal to `from` replaced by `to`.
fn replace_first(value: &PackedValue, from: &PackedValue, to: &PackedValue) -> PackedValue {
    let mut is_done = false;
    let mut frames = Vec::with_capacity(16);
    frames.push(ReplaceFrame::Visit(value));
    let mut results: Vec<PackedValue> = Vec::with_capacity(16);
    while let Some(frame) = frames.pop() {
        match frame {
            ReplaceFrame::Visit(current) => {
                if !is_done && current == from {
                    is_done = true;
                    results.push(to.clone());
                    continue;
                }
                match current {
                    PackedValue::Record(inner) => {
                        frames.push(ReplaceFrame::Record {
                            label: &inner.label,
                            count: inner.fields.len(),
                        });
                        for field in inner.fields.iter().rev() {
                            frames.push(ReplaceFrame::Visit(field));
                        }
                    }
                    PackedValue::Sequence(items) => {
                        frames.push(ReplaceFrame::Sequence { count: items.len() });
                        for item in items.iter().rev() {
                            frames.push(ReplaceFrame::Visit(item));
                        }
                    }
                    PackedValue::Boolean(_)
                    | PackedValue::Double(_)
                    | PackedValue::SignedInteger(_)
                    | PackedValue::String(_)
                    | PackedValue::ByteString(_)
                    | PackedValue::Symbol(_)
                    | PackedValue::Set(_)
                    | PackedValue::Dictionary(_)
                    | PackedValue::Embedded(_) => results.push(current.clone()),
                }
            }
            ReplaceFrame::Record { label, count } => {
                let start = results.len().saturating_sub(count);
                let fields = results.split_off(start);
                results.push(PackedValue::record(label.clone(), fields));
            }
            ReplaceFrame::Sequence { count } => {
                let start = results.len().saturating_sub(count);
                let items = results.split_off(start);
                results.push(PackedValue::Sequence(items));
            }
        }
    }
    assert!(is_done, "no {from:?} in {value:?}");
    assert_eq!(results.len(), 1);
    results.pop().expect("replaced root value")
}

/// The fields of a record.
fn fields_of(value: &PackedValue) -> &[PackedValue] {
    match value {
        PackedValue::Record(inner) => &inner.fields,
        other => panic!("expected a record, got {other:?}"),
    }
}
