use serde::Deserialize;
use serde::Serialize;

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DispatchDecisionKind {
    Applied,
    DuplicateReplay,
    Denied,
}

impl DispatchDecisionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::DuplicateReplay => "duplicate-replay",
            Self::Denied => "denied",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DispatchTransitionKind {
    Enqueued,
    Claimed,
    Acknowledged,
    RetryScheduled,
    DeadLettered,
    LeaseExtended,
    Redriven,
    DeadLetterCleaned,
    DuplicateReplay,
    DeniedPreserve,
}

impl DispatchTransitionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enqueued => "enqueued",
            Self::Claimed => "claimed",
            Self::Acknowledged => "acknowledged",
            Self::RetryScheduled => "retry-scheduled",
            Self::DeadLettered => "dead-lettered",
            Self::LeaseExtended => "lease-extended",
            Self::Redriven => "redriven",
            Self::DeadLetterCleaned => "dead-letter-cleaned",
            Self::DuplicateReplay => "duplicate-replay",
            Self::DeniedPreserve => "denied-preserve",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DispatchTimerIntentKind {
    ScheduleLeaseExpiry,
    CancelLeaseExpiry,
    ScheduleRetryEligibility,
    ScheduleDeadLetterRetention,
    CancelDeadLetterRetention,
}

impl DispatchTimerIntentKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ScheduleLeaseExpiry => "schedule-lease-expiry",
            Self::CancelLeaseExpiry => "cancel-lease-expiry",
            Self::ScheduleRetryEligibility => "schedule-retry-eligibility",
            Self::ScheduleDeadLetterRetention => "schedule-dead-letter-retention",
            Self::CancelDeadLetterRetention => "cancel-dead-letter-retention",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchTimerIntent {
    pub kind: DispatchTimerIntentKind,
    pub timer_id: String,
    pub item_ref: String,
    pub delivery_id: Option<String>,
    pub deadline_tick: u64,
    pub service_generation: u64,
    pub consistency_epoch: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchTransition {
    pub schema: String,
    pub decision: DispatchDecisionKind,
    pub kind: DispatchTransitionKind,
    pub request_ref: String,
    pub operation_ref: String,
    pub before_state_ref: String,
    pub after_state_ref: String,
    pub next_state: super::state::DispatchLedger,
    pub token: Option<super::state::DispatchToken>,
    pub timer_intents: Vec<DispatchTimerIntent>,
    pub issue: Option<super::issue::DispatchError>,
    pub prior_operation_ref: Option<String>,
    pub worker_dispatch_authorized: bool,
    pub external_effect_exactly_once: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchWorkerAdmission {
    pub content_verified: bool,
    pub provenance_current: bool,
    pub authority_current: bool,
    pub policy_current: bool,
    pub resource_admitted: bool,
    pub execution_admitted: bool,
    pub evidence_refs: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchWorkerPlan {
    pub schema: String,
    pub admitted: bool,
    pub delivery_id: String,
    pub item_ref: String,
    pub content_ref: String,
    pub issue: Option<super::issue::DispatchError>,
    pub external_effect_authorized: bool,
    pub exact_once_claimed: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveDispatchStatus {
    pub item_ref: String,
    pub delivery_id: String,
    pub consumer_id: String,
    pub attempt: u64,
    pub visibility_deadline_tick: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchStatus {
    pub schema: String,
    pub queue_id: String,
    pub state_ref: String,
    pub revision: u64,
    pub policy_ref: String,
    pub maximum_attempts: u64,
    pub ready_count: u32,
    pub retry_count: u32,
    pub in_flight_count: u32,
    pub dead_letter_count: u32,
    pub completed_count: u32,
    pub failed_attempt_count: u32,
    pub active_claims: Vec<ActiveDispatchStatus>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub truncated: bool,
    pub payloads_rendered: bool,
}
