mod records;
mod requests;
mod scopes;

pub use self::records::*;
pub use self::requests::*;
pub use self::scopes::*;

pub(super) type IoValue = preserves::IOValue;
pub(super) type Value<T> = preserves::Value<T>;
pub(super) type Failure = molten_node_host::error::Failure;
pub(super) type Result<T> = molten_node_host::error::Result<T>;

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value.as_ref())
}

pub use molten_coordination_core::dedup::ControlCommandScopeInput;
pub use molten_coordination_core::dedup::OperationIdInput;
pub use molten_coordination_core::dedup::SCOPE_ACTOR_TURN;
pub use molten_coordination_core::dedup::SCOPE_CONTROL_COMMAND;
pub use molten_coordination_core::dedup::SCOPE_JOB_WORKER;
pub use molten_coordination_core::dedup::SCOPE_PROTOCOL_SESSION;
pub use molten_coordination_core::dedup::SCOPE_REMOTE_TOPIC;
pub use molten_coordination_core::dedup::SCOPE_SERVICE_LIFECYCLE;
pub use molten_coordination_core::dedup::ScopeRefInput;

pub(super) const STORE_FILE: &str = "delivery-idempotency.redb";
pub(super) const STORE_WINDOWS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("delivery_windows_v1");
pub(super) const STORE_ENTRIES: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("delivery_dedup_entries_v1");
pub(super) const STORE_RECEIPTS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("delivery_idempotency_receipts_v1");
pub(super) const STORE_PINS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("delivery_retention_pins_v1");

pub(super) const MAX_REFS: usize = 4096;
pub(super) const MAX_DIAGNOSTICS: usize = 128;
pub(super) const MAX_SCOPE_NAME_LEN: usize = 256;
const _: () = assert!(MAX_REFS <= 100_000);
const _: () = assert!(MAX_DIAGNOSTICS <= 10_000);
const _: () = assert!(MAX_SCOPE_NAME_LEN <= 4096);
