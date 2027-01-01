use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ReplayDivergenceKind {
    None,
    Identity,
    Scheduler,
    Input,
    EffectRequest,
    EffectResponse,
    PolicyDecision,
    Action,
    Receipt,
    Output,
    StateHash,
    LiveEffect,
}

impl ReplayDivergenceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ReplayDivergenceKind::None => "none",
            ReplayDivergenceKind::Identity => "identity",
            ReplayDivergenceKind::Scheduler => "scheduler",
            ReplayDivergenceKind::Input => "input",
            ReplayDivergenceKind::EffectRequest => "effect-request",
            ReplayDivergenceKind::EffectResponse => "effect-response",
            ReplayDivergenceKind::PolicyDecision => "policy-decision",
            ReplayDivergenceKind::Action => "action",
            ReplayDivergenceKind::Receipt => "receipt",
            ReplayDivergenceKind::Output => "output",
            ReplayDivergenceKind::StateHash => "state-hash",
            ReplayDivergenceKind::LiveEffect => "live-effect",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplayFixtureVariant {
    Baseline,
    ChangedIdentity,
    ChangedScheduler,
    ChangedInput,
    ChangedEffectRequest,
    ChangedEffectResponse,
    ChangedPolicyDecision,
    ChangedAction,
    ChangedReceipt,
    ChangedOutput,
    ChangedStateHash,
    MissingRecordedEffect,
}

#[derive(Clone, Debug)]
pub struct ReplayFixtureRecord {
    pub value: IoValue,
    pub record_ref: String,
    pub identity_ref: String,
    pub effect_log_ref: String,
    pub final_state_ref: String,
    pub output_ref: String,
}

#[derive(Clone, Debug)]
pub struct ReplaySnapshotManifestBundle {
    pub value: IoValue,
    pub bundle_ref: String,
    pub effect_log_manifest_ref: String,
    pub turn_journal_manifest_ref: String,
    pub snapshot_manifest_ref: String,
    pub first_divergence_manifest_ref: Option<String>,
    pub debug_range_receipt_ref: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ReplayVerifyReceipt {
    pub value: IoValue,
    pub receipt_ref: String,
    pub decision: &'static str,
    pub divergence: ReplayDivergenceKind,
    pub first_divergence: Option<IoValue>,
}

#[derive(Clone, Debug)]
pub struct ReplayRollupInput {
    pub expected_ref: Option<String>,
    pub value: IoValue,
}

#[derive(Clone, Debug)]
pub struct ReplayRollupReceipt {
    pub value: IoValue,
    pub rollup_ref: String,
    pub decision: String,
    pub total_count: u64,
    pub pass_count: u64,
    pub deny_count: u64,
}

#[derive(Clone, Debug)]
pub struct ReplayIndexInput {
    pub expected_ref: Option<String>,
    pub value: IoValue,
}

#[derive(Clone, Debug)]
pub struct ReplayIndexReceipt {
    pub value: IoValue,
    pub index_ref: String,
    pub decision: String,
    pub total_count: u64,
    pub pass_count: u64,
    pub deny_count: u64,
    pub raw_receipt_count: u64,
    pub rollup_count: u64,
}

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
