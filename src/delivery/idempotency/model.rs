pub(super) type IoValue = preserves::IOValue;
pub(super) type Value<T> = preserves::Value<T>;
pub(super) type MoltenError = crate::error::Failure;
pub(super) type Result<T> = crate::error::Result<T>;

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value.as_ref())
}

pub use molten_coordination_core::operation_id::OperationIdInput;
pub use molten_coordination_core::operation_id::SCOPE_ACTOR_TURN;
pub use molten_coordination_core::operation_id::SCOPE_CONTROL_COMMAND;
pub use molten_coordination_core::operation_id::SCOPE_JOB_WORKER;
pub use molten_coordination_core::operation_id::SCOPE_PROTOCOL_SESSION;
pub use molten_coordination_core::operation_id::SCOPE_REMOTE_TOPIC;
pub use molten_coordination_core::operation_id::SCOPE_SERVICE_LIFECYCLE;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapPolicy {
    Deny,
    Retry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationId {
    pub operation_ref: String,
    pub scope_ref: String,
    pub producer: String,
    pub consumer: String,
    pub sequence: u64,
    pub intent: String,
    pub payload_ref: String,
    pub policy_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub window_ref: String,
    pub scope_ref: String,
    pub scope_profile: String,
    pub next_sequence: u64,
    pub lowest_retained: u64,
    pub retention_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupEntry {
    pub entry_ref: String,
    pub dedup_key: String,
    pub operation_ref: String,
    pub scope_ref: String,
    pub producer: String,
    pub consumer: String,
    pub sequence: u64,
    pub intent: String,
    pub payload_ref: String,
    pub semantic_result_ref: Option<String>,
    pub first_receipt_ref: String,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub decision: String,
    pub operation_ref: String,
    pub scope_ref: String,
    pub window_ref: String,
    pub prior_receipt_ref: Option<String>,
    pub semantic_result_ref: Option<String>,
    pub side_effect: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub operation: OperationId,
    pub window: Window,
    pub receipt: Receipt,
    pub entry: Option<DedupEntry>,
    pub should_commit_side_effect: bool,
    pub prior_semantic_result_ref: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdempotencyDecisionKind {
    First,
    Duplicate,
    Conflict,
    Stale,
    Gap,
    Retry,
}

impl IdempotencyDecisionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Duplicate => "duplicate",
            Self::Conflict => "conflict",
            Self::Stale => "stale",
            Self::Gap => "gap",
            Self::Retry => "retry",
        }
    }

    pub fn should_commit_side_effect(self) -> bool {
        matches!(self, Self::First)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyDecisionLaw {
    pub kind: IdempotencyDecisionKind,
    pub prior_receipt_ref: Option<String>,
    pub prior_semantic_result_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub should_commit_side_effect: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DecisionLawInput<'a> {
    pub operation: &'a OperationId,
    pub window: &'a Window,
    pub existing_entry: Option<&'a DedupEntry>,
    pub evidence_refs: &'a [String],
    pub gap_policy: GapPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckInput<'a> {
    pub root: &'a std::path::Path,
    pub scope_profile: &'a str,
    pub scope_ref: &'a str,
    pub producer: &'a str,
    pub consumer: &'a str,
    pub sequence: u64,
    pub intent: &'a str,
    pub payload_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub semantic_result_ref: Option<&'a str>,
    pub gap_policy: GapPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckRequest<'a> {
    pub scope_profile: &'a str,
    pub scope_ref: &'a str,
    pub producer: &'a str,
    pub consumer: &'a str,
    pub sequence: u64,
    pub intent: &'a str,
    pub payload_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub semantic_result_ref: Option<&'a str>,
    pub gap_policy: GapPolicy,
}

#[derive(Debug)]
pub struct CapabilityCheckInput<'a> {
    pub root: &'a crate::local_store::DeliveryStoreRoot,
    pub request: CheckRequest<'a>,
}

impl<'a> CheckInput<'a> {
    pub(super) fn request(&self) -> CheckRequest<'a> {
        CheckRequest {
            scope_profile: self.scope_profile,
            scope_ref: self.scope_ref,
            producer: self.producer,
            consumer: self.consumer,
            sequence: self.sequence,
            intent: self.intent,
            payload_ref: self.payload_ref,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
            semantic_result_ref: self.semantic_result_ref,
            gap_policy: self.gap_policy,
        }
    }
}

/// The delivery scope profile record, derived by `molten_coordination_core::operation_id`.
pub fn scope_profile_value(profile: &str, scope_name: &str, retention_refs: &[String]) -> Result<IoValue> {
    let value = molten_coordination_core::operation_id::scope_profile_value(profile, scope_name, retention_refs)
        .map_err(MoltenError::from_kernel)?;
    crate::preserves_rail::iovalue_from_packed(&value)
}

pub fn scope_ref(profile: &str, scope_name: &str) -> Result<String> {
    molten_coordination_core::operation_id::scope_ref(profile, scope_name).map_err(MoltenError::from_kernel)
}

pub fn remote_topic_scope_ref(topic: &str, consumer_peer: &str) -> Result<String> {
    scope_ref(SCOPE_REMOTE_TOPIC, &format!("{consumer_peer}:{topic}"))
}

pub fn protocol_session_scope_ref(protocol_ref: &str, session_id: &str) -> Result<String> {
    scope_ref(SCOPE_PROTOCOL_SESSION, &format!("{protocol_ref}:{session_id}"))
}

pub fn job_worker_scope_ref(job_ref: &str, target_peer: &str) -> Result<String> {
    scope_ref(SCOPE_JOB_WORKER, &format!("{target_peer}:{job_ref}"))
}

pub fn service_lifecycle_scope_ref(service_id: &str) -> Result<String> {
    scope_ref(SCOPE_SERVICE_LIFECYCLE, service_id)
}

pub fn control_command_scope_ref(group_ref: &str, client_session: &str) -> Result<String> {
    molten_coordination_core::operation_id::control_command_scope_ref(group_ref, client_session)
        .map_err(MoltenError::from_kernel)
}

/// The operation-id record, derived by `molten_coordination_core::operation_id`.
pub fn operation_id_value(input: &OperationIdInput) -> Result<IoValue> {
    let value = molten_coordination_core::operation_id::operation_id_value(input).map_err(MoltenError::from_kernel)?;
    crate::preserves_rail::iovalue_from_packed(&value)
}

pub fn derive_operation_id(input: OperationIdInput) -> Result<OperationId> {
    let derived =
        molten_coordination_core::operation_id::derive_operation_id(input).map_err(MoltenError::from_kernel)?;
    let value = crate::preserves_rail::iovalue_from_packed(&derived.value)?;
    let input = derived.input;
    Ok(OperationId {
        operation_ref: derived.operation_ref,
        scope_ref: input.scope_ref,
        producer: input.producer,
        consumer: input.consumer,
        sequence: input.sequence,
        intent: input.intent,
        payload_ref: input.payload_ref,
        policy_refs: input.policy_refs,
        value,
    })
}
