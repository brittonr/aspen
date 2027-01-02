use molten_core::coordination_delivery::*;

pub const DELIVERY_COMMIT_RECEIPT_SCHEMA: &str = "molten.coordination-delivery-commit-receipt.v1";
pub const DELIVERY_COMMIT_RECEIPT_RECORD: &str = "molten-coordination-delivery-commit-receipt-v1";
pub const DELIVERY_STATUS_RECORD: &str = "molten-coordination-delivery-status-v1";

const DELIVERY_RECEIPT_DOMAIN: &str = "onixresearch.molten.coordination-delivery-commit-receipt.v1";
const DELIVERY_STATUS_DOMAIN: &str = "onixresearch.molten.coordination-delivery-status.v1";
const MAX_DELIVERY_RECEIPT_BYTES: usize = 262_144;
const MAX_DELIVERY_STATUS_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ServiceStatus {
    Denied,
    DuplicateReplay,
    Applied,
    AlreadyApplied,
    AppliedAfterReconciliation,
    NotAppliedAfterReconciliation,
    Stale,
    Unknown,
}

impl ServiceStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Denied => "denied",
            Self::DuplicateReplay => "duplicate-replay",
            Self::Applied => "applied",
            Self::AlreadyApplied => "already-applied",
            Self::AppliedAfterReconciliation => "applied-after-reconciliation",
            Self::NotAppliedAfterReconciliation => "not-applied-after-reconciliation",
            Self::Stale => "stale",
            Self::Unknown => "unknown",
        }
    }

    pub const fn commit_confirmed(self) -> bool {
        matches!(self, Self::Applied | Self::AlreadyApplied | Self::AppliedAfterReconciliation)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitReceipt {
    pub queue_id: String,
    pub request_ref: String,
    pub operation_ref: String,
    pub before_state_ref: String,
    pub after_state_ref: String,
    pub revision: u64,
    pub status: ServiceStatus,
    pub currentness: DispatchCurrentness,
    pub durability: super::DurabilityOutcome,
    pub engine_epoch: u64,
    pub timer_refs: Vec<String>,
    pub failed_timer_refs: Vec<String>,
    pub status_ref: Option<String>,
    pub issue: Option<DispatchError>,
    pub authorizes_future_mutation: bool,
    pub authorizes_worker_effects: bool,
    pub claims_exactly_once: bool,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CanonicalCommitReceipt {
    pub receipt_ref: String,
    pub status: ServiceStatus,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

pub fn canonical_commit_receipt(receipt: &CommitReceipt) -> molten_node_host::error::Result<CanonicalCommitReceipt> {
    let has_empty_ref = [
        receipt.queue_id.as_str(),
        receipt.request_ref.as_str(),
        receipt.operation_ref.as_str(),
        receipt.before_state_ref.as_str(),
        receipt.after_state_ref.as_str(),
    ]
    .iter()
    .any(|value| value.is_empty());
    let has_forbidden_claim =
        receipt.authorizes_future_mutation || receipt.authorizes_worker_effects || receipt.claims_exactly_once;
    let has_non_claims_mismatch = receipt.non_claims != required_dispatch_non_claims();
    if has_empty_ref || has_forbidden_claim || has_non_claims_mismatch {
        return Err(molten_node_host::error::Failure::invalid_harness("coordination delivery receipt is invalid"));
    }
    let value = record(DELIVERY_COMMIT_RECEIPT_RECORD, vec![
        field("schema", string(DELIVERY_COMMIT_RECEIPT_SCHEMA)),
        field("queue-id", string(&receipt.queue_id)),
        field("request-ref", string(&receipt.request_ref)),
        field("operation-ref", string(&receipt.operation_ref)),
        field("before-state-ref", string(&receipt.before_state_ref)),
        field("after-state-ref", string(&receipt.after_state_ref)),
        field("revision", number(receipt.revision)),
        field("status", string(receipt.status.as_str())),
        field("currentness", string(receipt.currentness.as_str())),
        field("durability", string(receipt.durability.as_str())),
        field("engine-epoch", number(receipt.engine_epoch)),
        field("timer-refs", sequence(receipt.timer_refs.iter().map(string).collect())),
        field("failed-timer-refs", sequence(receipt.failed_timer_refs.iter().map(string).collect())),
        field("status-ref", optional_text(receipt.status_ref.as_deref())),
        field("issue", optional_text(receipt.issue.as_ref().map(DispatchError::code))),
        field("authorizes-future-mutation", boolean(receipt.authorizes_future_mutation)),
        field("authorizes-worker-effects", boolean(receipt.authorizes_worker_effects)),
        field("claims-exactly-once", boolean(receipt.claims_exactly_once)),
        field("non-claims", sequence(receipt.non_claims.iter().map(string).collect())),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    if bytes.len() > MAX_DELIVERY_RECEIPT_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "coordination delivery receipt exceeds its byte bound",
        ));
    }
    debug_assert!(bytes.len() <= MAX_DELIVERY_RECEIPT_BYTES);
    debug_assert!(!receipt.queue_id.is_empty());
    Ok(CanonicalCommitReceipt {
        receipt_ref: hash_bytes(DELIVERY_RECEIPT_DOMAIN, &bytes),
        status: receipt.status,
        value,
        bytes,
    })
}

pub fn identify_canonical_status(status: &DispatchStatus) -> molten_node_host::error::Result<String> {
    let active = status
        .active_claims
        .iter()
        .map(|claim| {
            record("active-claim", vec![
                string(&claim.item_ref),
                string(&claim.delivery_id),
                string(&claim.consumer_id),
                number(claim.attempt),
                number(claim.visibility_deadline_tick),
            ])
        })
        .collect();
    let value = record(DELIVERY_STATUS_RECORD, vec![
        field("schema", string(&status.schema)),
        field("queue-id", string(&status.queue_id)),
        field("state-ref", string(&status.state_ref)),
        field("revision", number(status.revision)),
        field("policy-ref", string(&status.policy_ref)),
        field("maximum-attempts", number(status.maximum_attempts)),
        field("ready-count", number(u64::from(status.ready_count))),
        field("retry-count", number(u64::from(status.retry_count))),
        field("in-flight-count", number(u64::from(status.in_flight_count))),
        field("dead-letter-count", number(u64::from(status.dead_letter_count))),
        field("completed-count", number(u64::from(status.completed_count))),
        field("failed-attempt-count", number(u64::from(status.failed_attempt_count))),
        field("active-claims", sequence(active)),
        field("resource-refs", sequence(status.resource_refs.iter().map(string).collect())),
        field("evidence-refs", sequence(status.evidence_refs.iter().map(string).collect())),
        field("truncated", boolean(status.truncated)),
        field("payloads-rendered", boolean(status.payloads_rendered)),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    if bytes.len() > MAX_DELIVERY_STATUS_BYTES || status.payloads_rendered {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "coordination delivery status is invalid or over bound",
        ));
    }
    debug_assert!(bytes.len() <= MAX_DELIVERY_STATUS_BYTES);
    debug_assert!(!status.payloads_rendered);
    Ok(hash_bytes(DELIVERY_STATUS_DOMAIN, &bytes))
}

fn hash_bytes(domain: &'static str, bytes: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(bytes);
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn optional_text(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_string_value(value)
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}
