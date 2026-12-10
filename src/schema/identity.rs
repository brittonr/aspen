type IoValue = preserves::IOValue;
type MoltenError = crate::failures::Failure;
type Record<T> = preserves::Record<T>;
type Result<T> = crate::failures::Result<T>;
type Value<T> = preserves::Value<T>;

use preserves::ValueImpl;

#[path = "identity/artifacts.rs"]
mod artifacts;
#[path = "identity/codec.rs"]
mod codec;
#[path = "identity/compatibility.rs"]
mod compatibility;
#[cfg(test)]
#[path = "identity/tests.rs"]
mod tests;

pub use self::artifacts::*;
pub use self::compatibility::compatibility_admits_effect_schema;
pub use self::compatibility::compatibility_admits_policy_contract_schema;
pub use self::compatibility::compatibility_admits_protocol_payload;
pub use self::compatibility::compatibility_admits_storage;
pub use self::compatibility::compatibility_receipt_value;
pub use self::compatibility::parse_compatibility;
pub use self::compatibility::parse_compatibility_receipt;
pub use self::compatibility::search_registry_by_fingerprint;

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

fn validate_content_ref(value: &str) -> Result<()> {
    crate::codec::validate_content_ref(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}
