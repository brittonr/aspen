use crate::*;

#[derive(Clone, Debug)]
pub struct ChaosScheduleInput {
    pub seed_ref: String,
    pub schedule_position: u64,
    pub event_ref: String,
    pub fault_kind: String,
    pub intensity_percent: u64,
}

#[derive(Clone, Debug)]
pub struct ChaosScheduleReceipt {
    pub value: IoValue,
    pub schedule_ref: String,
    pub decision: String,
}

#[derive(Clone, Debug)]
pub struct TracePrivacyInput {
    pub trace_ref: String,
    pub snapshot_ref: String,
    pub requester_ref: String,
    pub policy_ref: String,
    pub has_export_authority: bool,
    pub contains_sensitive_refs: bool,
}

#[derive(Clone, Debug)]
pub struct TracePrivacyReceipt {
    pub value: IoValue,
    pub receipt_ref: String,
    pub decision: String,
}

#[derive(Clone, Debug)]
pub struct DeterministicIntegrationInput {
    pub integration_kind: String,
    pub handler_profile_ref: String,
    pub effect_log_ref: String,
    pub snapshot_ref: String,
    pub gate_ref: String,
    pub admitted_live_effects: bool,
}

#[derive(Clone, Debug)]
pub struct DeterministicIntegrationReceipt {
    pub value: IoValue,
    pub receipt_ref: String,
    pub decision: String,
}
