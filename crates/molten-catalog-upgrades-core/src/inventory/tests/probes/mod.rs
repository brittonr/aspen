//! Classification probe tests: each value is built exactly as the parity capture built it, its
//! canonical ref is checked against the capture, and its labels against the labels the capture's
//! catalog listing carried after the shell's `ledger-artifact` and `ledger-kind` labels.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod octet;
mod trails;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::inventory::tests::fixtures::*;
use crate::inventory::*;

pub struct LabelPin<'a> {
    pub value_hex: &'a str,
    pub labels: &'a str,
}

/// Asserts `value` is the captured value `pin.value_hex` and `probe` labels it `pin.labels`
/// (`|`-separated).
pub fn assert_labels(probe: Probe, value: &PackedValue, pin: LabelPin<'_>) {
    let expected = pin.labels.split('|').map(str::to_string).collect::<Vec<_>>();
    assert_eq!((canonical_hash(value), probe(value)), (blake(pin.value_hex), Ok(Some(expected))));
}

pub fn checks(names: &[&str]) -> PackedValue {
    let pairs = names.iter().map(|name| (*name, "pass")).collect::<Vec<_>>();
    molten_preserves_core::build::checks_value(&pairs)
}

/// `<counts <name 1> <name 2> ...>`.
pub fn counts(names: &[&str]) -> PackedValue {
    let fields = (1_u64..).zip(names).map(|(count, name)| record(name, vec![u64_value(count)]));
    record("counts", fields.collect())
}

/// `<label ["item-0" ...]>` with `count` items.
pub(super) fn items(label: &str, count: usize) -> PackedValue {
    record(label, vec![sequence(
        (0..count).map(|index| string(format!("item-{index}"))).collect(),
    )])
}

/// `<label "f0" "f1" ...>` of `arity` fields with `overrides` at their indexes.
pub(super) fn fields_with(label: &str, arity: usize, overrides: Vec<(usize, PackedValue)>) -> PackedValue {
    let mut fields = (0..arity).map(|index| string(format!("f{index}"))).collect::<Vec<_>>();
    for (index, value) in overrides {
        fields[index] = value;
    }
    record(label, fields)
}
