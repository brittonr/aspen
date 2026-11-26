type IoValue = preserves::IOValue;

use crate::bounded::PushLimited;
type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type OrderedSet<T> = std::collections::BTreeSet<T>;
type Record<T> = preserves::Record<T>;
type Value<T> = preserves::Value<T>;
type MoltenError = crate::error::Failure;
type Result<T> = crate::error::Result<T>;
type ControlRegistryRuntime = crate::raft_control_plane::ControlRegistryRuntime;
type RaftReadReceipt = crate::raft_control_plane::RaftReadReceipt;

const COORDINATION_APPLY_REPORT_SCHEMA: &str = crate::preserves_rail::COORDINATION_APPLY_REPORT_SCHEMA;
const COORDINATION_FENCING_TOKEN_SCHEMA: &str = crate::preserves_rail::COORDINATION_FENCING_TOKEN_SCHEMA;
const COORDINATION_RECEIPT_SCHEMA: &str = crate::preserves_rail::COORDINATION_RECEIPT_SCHEMA;
const COORDINATION_REQUEST_SCHEMA: &str = crate::preserves_rail::COORDINATION_REQUEST_SCHEMA;
const COORDINATION_SERVICE_MANIFEST_SCHEMA: &str = crate::preserves_rail::COORDINATION_SERVICE_MANIFEST_SCHEMA;
const COORDINATION_STATE_SNAPSHOT_SCHEMA: &str = crate::preserves_rail::COORDINATION_STATE_SNAPSHOT_SCHEMA;
const COORDINATION_STATUS_ASSERTION_SCHEMA: &str = crate::preserves_rail::COORDINATION_STATUS_ASSERTION_SCHEMA;
const COORDINATION_COMMIT_INTENT_SCHEMA: &str = "molten.coordination.commit-intent.v1";

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn content_ref_from_bytes(bytes: &[u8]) -> String {
    crate::preserves_rail::content_ref_from_bytes(bytes)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

fn validate_content_ref(value: &str) -> Result<()> {
    crate::preserves_rail::validate_content_ref(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

pub use molten_coordination_core::vocab::OP_ACQUIRE;
pub use molten_coordination_core::vocab::OP_ARRIVE;
pub use molten_coordination_core::vocab::OP_DEQUEUE;
pub use molten_coordination_core::vocab::OP_ELECT;
pub use molten_coordination_core::vocab::OP_ENQUEUE;
pub use molten_coordination_core::vocab::OP_EXPIRE;
pub use molten_coordination_core::vocab::OP_READ;
pub use molten_coordination_core::vocab::OP_REGISTER;
pub use molten_coordination_core::vocab::OP_RELEASE;
pub use molten_coordination_core::vocab::OP_RESIGN;
pub use molten_coordination_core::vocab::OP_UNREGISTER;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LINEARIZABLE;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_COMMITTED;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_STALE;
pub use molten_coordination_core::vocab::SERVICE_BARRIER;
pub use molten_coordination_core::vocab::SERVICE_ELECTION;
pub use molten_coordination_core::vocab::SERVICE_LOCK;
pub use molten_coordination_core::vocab::SERVICE_QUEUE;
pub use molten_coordination_core::vocab::SERVICE_RATE_LIMIT;
pub use molten_coordination_core::vocab::SERVICE_REGISTRY;
pub use molten_coordination_core::vocab::SERVICE_SEMAPHORE;

const TRANSITION_KIND_ADVANCE: &str = "advance";
const TRANSITION_KIND_DENY_PRESERVE: &str = "deny-preserve";
const TRANSITION_KIND_DUPLICATE_REPLAY: &str = "duplicate-replay";
const TRANSITION_KIND_CONFLICTING_DUPLICATE: &str = "conflicting-duplicate-deny";
const TRANSITION_KIND_READ_OBSERVE: &str = "read-observe";

const SHELL_INTENT_COMMIT: &str = "control-plane-commit";
const SHELL_INTENT_ASSERT_STATUS: &str = "dataspace-status-assertion";
const SHELL_INTENT_EMIT_RECEIPT: &str = "emit-coordination-receipt";
const SHELL_INTENT_REPLAY_OUTPUT: &str = "return-prior-output";

const COORDINATION_RECEIPT_FIELD_COUNT: usize = 13;
const COORDINATION_TRANSITION_FIELD_COUNT: usize = 8;

const COORDINATION_NAMESPACE_PREFIX: &str = "coordination";
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_BARRIER_PARTIES;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_LEASE_TICKS;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_QUEUE_CAPACITY;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_RATE_LIMIT;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_SEMAPHORE_CAPACITY;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_SERVICE_ID;
pub use molten_coordination_core::vocab::MAX_COORDINATION_LEASE_TICKS;
pub use molten_coordination_core::vocab::MAX_COORDINATION_TIME_TICKS;

use molten_coordination_core::vocab::MAX_COORDINATION_CHECKS;
use molten_coordination_core::vocab::MAX_COORDINATION_DIAGNOSTICS;
use molten_coordination_core::vocab::MAX_COORDINATION_ITEMS;
use molten_coordination_core::vocab::MAX_COORDINATION_KEY_LEN;
use molten_coordination_core::vocab::MAX_COORDINATION_REFS;
use molten_coordination_core::vocab::MAX_COORDINATION_SERVICES;

pub use molten_coordination_core::state::BarrierState;
pub use molten_coordination_core::state::CoordinationState;
pub use molten_coordination_core::state::CoordinationTokenClaim;
pub use molten_coordination_core::state::ElectionState;
pub use molten_coordination_core::state::LockState;
pub use molten_coordination_core::state::RegistryEntry;
pub use molten_coordination_core::time::CoordinationClockPort;
pub use molten_coordination_core::time::CoordinationTimeSample;
use molten_coordination_core::time::SharedClockReading;
