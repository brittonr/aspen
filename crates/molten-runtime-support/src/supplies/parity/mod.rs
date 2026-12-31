//! Byte parity of the kernel's canonical encodings with the pre-extraction `IOValue` builders.
//!
//! Each oracle rebuilds a record exactly as the root `supplies` module built it before the
//! extraction, with the rail's `IOValue` builders. The kernel's `PackedValue` must have the same
//! canonical bytes (so the same `blake3:` identity), and the rail bridge must map the oracle onto
//! the kernel value. The `Failure` conversion tests check class and text at the shell boundary.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

#![cfg(test)]

mod grants;
mod records;
mod refusals;

use super::*;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;

fn io_record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

fn io_string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

fn io_u64(value: u64) -> IoValue {
    molten_preserves_shell::u64_value(value)
}

fn io_sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

fn io_strings(values: &[String]) -> IoValue {
    io_sequence(values.iter().map(io_string).collect())
}

/// The pre-extraction `optional_ref_value`: `<none>` or `<some "...">`.
fn io_optional_ref(value: Option<&str>) -> IoValue {
    value.map_or_else(|| io_record("none", Vec::new()), |value| io_record("some", vec![io_string(value)]))
}

/// The pre-extraction `optional_u64_value`: `<none>` or `<some n>`.
fn io_optional_u64(value: Option<u64>) -> IoValue {
    value.map_or_else(|| io_record("none", Vec::new()), |value| io_record("some", vec![io_u64(value)]))
}

/// `<checks [<check name "pass"> ...]>`.
fn io_checks(names: &[&str]) -> IoValue {
    io_record("checks", vec![io_sequence(
        names.iter().map(|name| io_record("check", vec![io_string(name), io_string("pass")])).collect(),
    )])
}

/// The kernel value and the oracle have the same canonical bytes, and the bridge maps one onto
/// the other.
fn assert_same_bytes(packed: &PackedValue, oracle: &IoValue) {
    let oracle_ref = molten_preserves_shell::canonical_hash(oracle).expect("oracle canonical hash");
    assert_eq!(molten_preserves_core::build::canonical_hash(packed), oracle_ref);
    assert_eq!(&molten_preserves_shell::packed_from_iovalue(oracle).expect("bridge oracle"), packed);
}

fn ref_for(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}
