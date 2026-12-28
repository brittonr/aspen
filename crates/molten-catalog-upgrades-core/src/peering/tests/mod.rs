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
    match value {
        PackedValue::String(text) => text.contains(needle),
        PackedValue::Record(inner) => inner.fields.iter().any(|field| contains_text(field, needle)),
        PackedValue::Sequence(items) => items.iter().any(|item| contains_text(item, needle)),
        _ => false,
    }
}

/// `value` with its first (pre-order) subtree equal to `from` replaced by `to`.
fn replace_first(value: &PackedValue, from: &PackedValue, to: &PackedValue) -> PackedValue {
    let mut is_done = false;
    let replaced = replace(value, from, to, &mut is_done);
    assert!(is_done, "no {from:?} in {value:?}");
    replaced
}

fn replace(value: &PackedValue, from: &PackedValue, to: &PackedValue, is_done: &mut bool) -> PackedValue {
    if !*is_done && value == from {
        *is_done = true;
        return to.clone();
    }
    match value {
        PackedValue::Record(inner) => PackedValue::record(
            (*inner.label).clone(),
            inner.fields.iter().map(|field| replace(field, from, to, is_done)).collect(),
        ),
        PackedValue::Sequence(items) => {
            PackedValue::Sequence(items.iter().map(|item| replace(item, from, to, is_done)).collect())
        }
        other => other.clone(),
    }
}

/// The fields of a record.
fn fields_of(value: &PackedValue) -> &[PackedValue] {
    match value {
        PackedValue::Record(inner) => &inner.fields,
        other => panic!("expected a record, got {other:?}"),
    }
}
