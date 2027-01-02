pub(super) type IoValue = preserves::IOValue;
pub(super) type Value<T> = preserves::Value<T>;

pub(super) type LocalStorePath = crate::local_store::Locator;
pub(super) type Path = std::path::Path;
#[cfg(test)]
pub(super) type PathBuf = std::path::PathBuf;
pub(super) type Failure = crate::failures::Failure;
pub(super) type Result<T> = crate::failures::Result<T>;
pub(super) type RuntimeEvent = crate::engine::RuntimeEvent;
pub(super) type RuntimeState = crate::engine::RuntimeState;
pub(super) type RuntimeStep = crate::engine::RuntimeStep;
pub(super) type RuntimeScopeCleanup = crate::engine::RuntimeScopeCleanup;
pub(super) type RuntimeValue = crate::engine::RuntimeValue;

pub(super) const ADMISSION_RECEIPT_SCHEMA: &str = crate::codec::REMOTE_DATASPACE_ADMISSION_RECEIPT_SCHEMA;
pub(super) const DELIVERY_LOG_SCHEMA: &str = crate::codec::REMOTE_DATASPACE_DELIVERY_LOG_SCHEMA;
pub(super) const ENVELOPE_SCHEMA: &str = crate::codec::REMOTE_DATASPACE_ENVELOPE_SCHEMA;
pub(super) const GATE_RECEIPT_SCHEMA: &str = crate::codec::REMOTE_DATASPACE_GATE_RECEIPT_SCHEMA;
pub(super) const TRANSPORT_RECEIPT_SCHEMA: &str = crate::codec::REMOTE_DATASPACE_TRANSPORT_RECEIPT_SCHEMA;

pub(super) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    crate::codec::canonical_bytes(value)
}

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(super) fn content_ref_from_bytes(bytes: &[u8]) -> String {
    crate::codec::content_ref_from_bytes(bytes)
}

pub(super) fn content_ref_hex(value: &str) -> Result<&str> {
    crate::codec::content_ref_hex(value)
}

pub(super) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    crate::codec::parse_canonical_bytes(bytes)
}

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(super) fn validate_content_ref(value: &str) -> Result<()> {
    crate::codec::validate_content_ref(value)
}

pub(super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

mod stores {
    use super::*;

    pub const LOCAL_GOSSIP_TRANSPORT: &str = "iroh-local-gossip";
    pub const LIVE_GOSSIP_TRANSPORT: &str = "iroh-gossip";

    pub type CapabilityDataspaceRoot = crate::local_store::DataspaceStoreRoot;

    pub fn open_capability_dataspace_root(root: &Path) -> Result<CapabilityDataspaceRoot> {
        crate::local_store::DataspaceStoreRoot::open(root)
    }
}
pub use self::stores::*;

pub(super) const MAX_REPLAY_EVENTS: usize = 4_096;
const _: () = assert!(MAX_REPLAY_EVENTS > 0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Operation {
    Message,
    Assert,
    Retract,
    Observe,
}

impl Operation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Assert => "assert",
            Self::Retract => "retract",
            Self::Observe => "observe",
        }
    }

    pub(super) fn parse(value: &str) -> Result<Self> {
        match value {
            "message" => Ok(Self::Message),
            "assert" => Ok(Self::Assert),
            "retract" => Ok(Self::Retract),
            "observe" => Ok(Self::Observe),
            _ => Err(Failure::invalid_harness(format!("unsupported remote dataspace operation {value}"))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub envelope_ref: String,
    pub from_peer: String,
    pub from_actor: String,
    pub to_peer: String,
    pub topic: String,
    pub operation: Operation,
    pub payload: IoValue,
    pub content_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub sequence: u64,
    pub operation_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchange {
    pub envelope_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub envelope: Envelope,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeliveryEvidence {
    pub peer_bootstrap_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub authority_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub events: Vec<RuntimeEvent>,
    pub admission_receipt_value: IoValue,
    pub turn_journal_context_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotentApplied {
    pub events: Vec<RuntimeEvent>,
    pub admission_receipt_value: IoValue,
    pub turn_journal_context_ref: String,
    pub idempotency_receipt_value: IoValue,
    pub operation_ref: String,
    pub prior_semantic_result_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryLog {
    pub log_ref: String,
    pub replayable: bool,
    pub entries: Vec<Delivery>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwoPeerHarness {
    pub delivery_log: DeliveryLog,
    pub admission_receipt_value: IoValue,
    pub receipt_value: IoValue,
    pub observed_events: Vec<RuntimeEvent>,
    pub replayed_events: Vec<RuntimeEvent>,
}

mod inputs {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EnvelopeInput {
        pub from_peer: String,
        pub from_actor: String,
        pub to_peer: String,
        pub topic: String,
        pub operation: Operation,
        pub payload: IoValue,
        pub content_refs: Vec<String>,
        pub capability_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
    }

    pub struct AssertEnvelopeInput<'a> {
        pub from_peer: &'a str,
        pub from_actor: &'a str,
        pub to_peer: &'a str,
        pub topic: &'a str,
        pub payload: IoValue,
        pub capability_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
    }

    pub struct LocalTransportReceiptInput<'a> {
        pub operation: &'a str,
        pub decision: &'a str,
        pub node: &'a str,
        pub envelope: &'a Envelope,
        pub diagnostics: Vec<String>,
        pub checks: Vec<(String, String)>,
    }

    pub struct TransportReceiptInput<'a> {
        pub transport: &'a str,
        pub operation: &'a str,
        pub decision: &'a str,
        pub node: &'a str,
        pub envelope: &'a Envelope,
        pub diagnostics: Vec<String>,
        pub checks: Vec<(String, String)>,
    }
}
pub use self::inputs::*;

pub(super) struct AdmissionReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) envelope: &'a Envelope,
    pub(super) transport_receipt_ref: &'a str,
    pub(super) evidence: &'a DeliveryEvidence,
    pub(super) turn_context_refs: &'a [String],
    pub(super) diagnostics: Vec<String>,
}
