use super::model::*;

/// Structured cause of automatic actor quarantine.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum QuarantineReason {
    ActorTrap {
        detail: String,
    },
    BudgetExceeded {
        budget_kind: String,
        observed: u64,
        max_allowed: u64,
    },
    ReplayDivergence {
        expected_state_ref: String,
        actual_state_ref: String,
    },
}

impl QuarantineReason {
    pub const fn kind_str(&self) -> &'static str {
        match self {
            Self::ActorTrap { .. } => "actor-trap",
            Self::BudgetExceeded { .. } => "budget-exceeded",
            Self::ReplayDivergence { .. } => "replay-divergence",
        }
    }

    pub fn detail_string(&self) -> String {
        match self {
            Self::ActorTrap { detail } => detail.clone(),
            Self::BudgetExceeded {
                budget_kind,
                observed,
                max_allowed,
            } => format!("{budget_kind}:observed={observed}:limit={max_allowed}"),
            Self::ReplayDivergence {
                expected_state_ref,
                actual_state_ref,
            } => format!("expected={expected_state_ref}:actual={actual_state_ref}"),
        }
    }
}

/// Sealed replay capsule emitted automatically when an actor traps, breaches budget,
/// or diverges during execution/failover replay.
///
/// [`QuarantineReplayCapsule::canonical_value`] encodes the exact Preserves record
/// ingested by `molten-playback` (`first_divergence` inspection) and `molten-world-replay`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuarantineReplayCapsule {
    pub schema: String,
    pub capsule_ref: String,
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub failed_seq: u64,
    pub reason: QuarantineReason,
    pub expected_state_ref: String,
    pub actual_state_ref: String,
    pub input_ref: String,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub policy_decision_ref: String,
    pub action_ref: String,
    pub receipt_ref: String,
    pub output_ref: String,
    pub replayed_log_len: usize,
}

impl QuarantineReplayCapsule {
    /// Encodes the capsule as a canonical Preserves record for `molten-playback`
    /// and `molten-world-replay` ingestion.
    pub fn canonical_value(&self) -> preserves::IOValue {
        molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            molten_preserves_shell::string(&self.schema),
            molten_preserves_shell::string(&self.actor_id),
            molten_preserves_shell::string(&self.node_id),
            molten_preserves_shell::u64_value(self.placement_epoch),
            molten_preserves_shell::u64_value(self.failed_seq),
            molten_preserves_shell::string(self.reason.kind_str()),
            molten_preserves_shell::string(self.reason.detail_string()),
            molten_preserves_shell::string(&self.expected_state_ref),
            molten_preserves_shell::string(&self.actual_state_ref),
            molten_preserves_shell::string(&self.input_ref),
            molten_preserves_shell::string(&self.effect_request_ref),
            molten_preserves_shell::string(&self.effect_response_ref),
            molten_preserves_shell::string(&self.policy_decision_ref),
            molten_preserves_shell::string(&self.action_ref),
            molten_preserves_shell::string(&self.receipt_ref),
            molten_preserves_shell::string(&self.output_ref),
        ])
    }
}

/// Output produced by applying one deterministic actor command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorStepResult {
    pub new_state: Vec<u8>,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub output_ref: String,
}

/// Deterministic actor state-transition port executed under [`crate::dispatch::ClusterActorRouter`]
/// fencing.
pub trait ClusterActorHandler {
    fn apply(&mut self, state: &[u8], command_id: &str, payload: &[u8]) -> Result<ActorStepResult, QuarantineReason>;
}

/// Receipt returned when an actor command commits or is deduplicated cleanly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorInvocationReceipt {
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub seq: u64,
    pub command_id: String,
    pub after_state_ref: String,
    pub output_ref: String,
    pub deduplicated: bool,
}

/// Receipt emitted on a lease-fenced failover or graceful drain/failback (`B -> C` or `C -> B`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailoverReceipt {
    pub actor_id: String,
    pub previous_owner: String,
    pub previous_epoch: u64,
    pub new_owner: String,
    pub new_epoch: u64,
    pub replayed_entries: usize,
    pub verified_state_ref: String,
    pub lease: ActorPlacementLease,
}
