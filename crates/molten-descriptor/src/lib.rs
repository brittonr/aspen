//! Schema identity artifacts, normalized structural fingerprints, directional aliases,
//! compatibility decisions, and registry search for Aspen.

#![forbid(unsafe_code)]

type IoValue = preserves::IOValue;
type Failure = molten_node_host::error::Failure;
type Record<T> = preserves::Record<T>;
type Result<T> = molten_node_host::error::Result<T>;
type Value<T> = preserves::Value<T>;

use preserves::ValueImpl;

mod artifacts;
mod codec;
mod compatibility;
#[cfg(test)]
mod tests;

pub use self::artifacts::*;
pub use self::compatibility::SchemaComparison;
pub use self::compatibility::admission_receipt_value;
pub use self::compatibility::admits_effect_schema;
pub use self::compatibility::admits_policy_contract_schema;
pub use self::compatibility::admits_protocol_payload;
pub use self::compatibility::admits_storage;
pub use self::compatibility::parse_admission;
pub use self::compatibility::parse_admission_receipt;
pub use self::compatibility::search_registry_by_fingerprint_with_chunk_store;

fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_shell::validate_content_ref(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    molten_preserves_shell::value_to_iovalue(value)
}
