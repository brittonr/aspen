use serde::Deserialize;
use serde::Serialize;

use super::constants::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchItem {
    pub item_ref: String,
    pub content_ref: String,
    pub metadata_ref: String,
    pub metadata_bytes: u32,
    pub enqueue_sequence: u64,
    pub policy_ref: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReadyDispatch {
    pub item: DispatchItem,
    pub eligible_at_tick: u64,
    pub cycle: u32,
    pub attempts_in_cycle: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchToken {
    pub token_ref: String,
    pub delivery_id: String,
    pub queue_id: String,
    pub item_ref: String,
    pub consumer_id: String,
    pub attempt: u64,
    pub cycle: u32,
    pub fencing_token: u64,
    pub claimed_at_tick: u64,
    pub visibility_deadline_tick: u64,
    pub consistency_epoch: u64,
    pub service_generation: u64,
    pub policy_ref: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveDispatch {
    pub item: DispatchItem,
    pub token: DispatchToken,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchAttempt {
    pub delivery_id: String,
    pub item_ref: String,
    pub consumer_id: String,
    pub attempt: u64,
    pub cycle: u32,
    pub outcome: String,
    pub operation_id: String,
    pub observed_at_tick: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeadLetterDispatch {
    pub item: DispatchItem,
    pub entered_at_tick: u64,
    pub cycle: u32,
    pub attempts_in_cycle: u64,
    pub total_attempts: u64,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedDispatch {
    pub item: DispatchItem,
    pub delivery_id: String,
    pub acknowledged_at_tick: u64,
    pub total_attempts: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AppliedDispatchOperation {
    pub request_ref: String,
    pub operation_ref: String,
    pub operation_kind: String,
    pub item_ref: Option<String>,
    pub token_ref: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchLedger {
    pub schema: String,
    pub queue_id: String,
    pub policy_ref: String,
    pub service_generation: u64,
    pub consistency_epoch: u64,
    pub revision: u64,
    pub next_sequence: u64,
    pub next_fencing_token: u64,
    pub ready: alloc::collections::BTreeMap<String, ReadyDispatch>,
    pub in_flight: alloc::collections::BTreeMap<String, ActiveDispatch>,
    pub dead_letter: alloc::collections::BTreeMap<String, DeadLetterDispatch>,
    pub completed: alloc::collections::BTreeMap<String, CompletedDispatch>,
    pub attempts: alloc::collections::BTreeMap<String, Vec<DispatchAttempt>>,
    pub operations: alloc::collections::BTreeMap<String, AppliedDispatchOperation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchLedgerEpoch {
    pub service_generation: u64,
    pub consistency_epoch: u64,
}

impl DispatchLedger {
    pub fn empty(queue_id: impl Into<String>, policy_ref: impl Into<String>, epoch: DispatchLedgerEpoch) -> Self {
        Self {
            schema: DELIVERY_STATE_SCHEMA.to_string(),
            queue_id: queue_id.into(),
            policy_ref: policy_ref.into(),
            service_generation: epoch.service_generation,
            consistency_epoch: epoch.consistency_epoch,
            revision: INITIAL_DELIVERY_REVISION,
            next_sequence: INITIAL_DELIVERY_SEQUENCE,
            next_fencing_token: INITIAL_DELIVERY_FENCING_TOKEN,
            ready: alloc::collections::BTreeMap::new(),
            in_flight: alloc::collections::BTreeMap::new(),
            dead_letter: alloc::collections::BTreeMap::new(),
            completed: alloc::collections::BTreeMap::new(),
            attempts: alloc::collections::BTreeMap::new(),
            operations: alloc::collections::BTreeMap::new(),
        }
    }
}
