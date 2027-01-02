use super::*;

mod batch;
mod effects;
#[cfg(test)]
mod intent;

pub use self::effects::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReplicaEffectKind {
    PersistHardState,
    PersistRebuildMarker,
    PersistEntries,
    FlushLog,
    PersistCommit,
    PersistSnapshot,
    Send,
    ArmElectionTimer,
    ArmHeartbeatTimer,
    RestoreApplicationSnapshot,
    ApplyCommitted,
    ProposalOutcome,
    ReadOutcome,
    LifecycleChanged,
}

impl ReplicaEffectKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PersistHardState => "persist-hard-state",
            Self::PersistRebuildMarker => "persist-rebuild-marker",
            Self::PersistEntries => "persist-entries",
            Self::FlushLog => "flush-log",
            Self::PersistCommit => "persist-commit",
            Self::PersistSnapshot => "persist-snapshot",
            Self::Send => "send",
            Self::ArmElectionTimer => "arm-election-timer",
            Self::ArmHeartbeatTimer => "arm-heartbeat-timer",
            Self::RestoreApplicationSnapshot => "restore-application-snapshot",
            Self::ApplyCommitted => "apply-committed",
            Self::ProposalOutcome => "proposal-outcome",
            Self::ReadOutcome => "read-outcome",
            Self::LifecycleChanged => "lifecycle-changed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaEffectObservation {
    pub sequence: u32,
    pub kind: ReplicaEffectKind,
    pub evidence_ref: String,
}

/// A transport attempt failed; unlike effect observations, this carries no success evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaSendFailureObservation {
    pub sequence: u32,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutedReplicaTransition {
    pub next: ReplicaState,
    pub observations: Vec<ReplicaEffectObservation>,
    pub transport_failures: Vec<ReplicaSendFailureObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedReplicaTransition {
    pub retained: ReplicaState,
    pub planned: ReplicaState,
    pub completed: Vec<ReplicaEffectObservation>,
    pub transport_failures: Vec<ReplicaSendFailureObservation>,
    pub failed_kind: ReplicaEffectKind,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReplicaExecutionOutcome {
    Applied(ExecutedReplicaTransition),
    Denied { retained: ReplicaState, diagnostic: String },
    Failed(Box<FailedReplicaTransition>),
}

/// Whether persisting hard state must mark the replica as requiring recovery on restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HardStateRecovery {
    NotRequired,
    Required,
}

impl HardStateRecovery {
    pub const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }
}

impl From<bool> for HardStateRecovery {
    fn from(is_required: bool) -> Self {
        if is_required { Self::Required } else { Self::NotRequired }
    }
}

/// Whether log entries above the snapshot boundary are kept or discarded when persisting a
/// snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SuffixRetention {
    Discard,
    Retain,
}

impl SuffixRetention {
    pub const fn is_retained(self) -> bool {
        matches!(self, Self::Retain)
    }
}

impl From<bool> for SuffixRetention {
    fn from(is_retained: bool) -> Self {
        if is_retained { Self::Retain } else { Self::Discard }
    }
}

// r[impl molten.fabric_consistency.live_service_ports]
pub async fn execute_scoped_replica_start<P: LiveReplicaEffectPorts>(
    plan: &ReplicaStartPlan,
    ports: &mut P,
) -> ReplicaExecutionOutcome {
    batch::execute_planned_transition(
        &plan.state,
        ReplicaTransition {
            next: plan.state.clone(),
            effects: plan.initial_effects.clone(),
        },
        ports,
        false,
    )
    .await
}

// r[impl molten.fabric_consistency.live_service_ports]
pub async fn execute_replica_event<P: LiveReplicaEffectPorts>(
    state: &ReplicaState,
    event: ReplicaEvent,
    ports: &mut P,
) -> ReplicaExecutionOutcome {
    let is_after_timeout = matches!(event, ReplicaEvent::ElectionTimeout { .. });
    let planned = match apply_replica_event(state, event) {
        Ok(planned) => planned,
        Err(error) => {
            return ReplicaExecutionOutcome::Denied {
                retained: state.clone(),
                diagnostic: error.to_string(),
            };
        }
    };
    batch::execute_planned_transition(state, planned, ports, is_after_timeout).await
}
