use std::future::Future;

use super::*;

mod batch;
mod effects;
#[cfg(test)]
mod intent;

/// One result per envelope of a send round, in the round's order.
pub type ReplicaSendRoundFuture<'a> =
    std::pin::Pin<Box<dyn Future<Output = Vec<crate::failures::Result<String>>> + Send + 'a>>;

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

/// What a snapshot persistence leaves in place, taken from the transition's planned state: the hard
/// state, the log entries above the snapshot boundary, and an unfinished rebuild. A durability port
/// that compacts records the snapshot covers rewrites exactly this state before it truncates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplicaRetainedState<'a> {
    pub term: u64,
    pub voted_for: Option<&'a str>,
    pub entries: &'a [ReplicatedEntry],
    /// The cause of the rebuild the member is in, whose durable marker must outlive compaction.
    pub rebuild: Option<RebuildCause>,
}

impl<'a> ReplicaRetainedState<'a> {
    pub fn after(planned: &'a ReplicaState, snapshot: &ReplicaSnapshot) -> Self {
        let start = planned.log.partition_point(|entry| entry.index <= snapshot.last_included_index);
        Self {
            term: planned.current_term,
            voted_for: planned.voted_for.as_deref(),
            entries: &planned.log[start..],
            rebuild: match &planned.rejoin {
                ReplicaRejoin::Rebuilding(rebuild) => Some(rebuild.cause),
                ReplicaRejoin::Voter | ReplicaRejoin::Recovering(_) | ReplicaRejoin::VoteFenced { .. } => None,
            },
        }
    }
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

pub trait ReplicaDurabilityEffects {
    fn persist_hard_state(
        &mut self,
        term: u64,
        voted_for: Option<&str>,
        recovery: HardStateRecovery,
    ) -> crate::failures::Result<String>;

    /// Durably record that this member rebuilds after losing its Raft state (`Some(cause)`), or
    /// that its rebuild was admitted (`None`). Recovery replay takes the latest record.
    fn persist_rebuild_marker(&mut self, rebuild: Option<RebuildCause>) -> crate::failures::Result<String>;

    fn persist_entries(
        &mut self,
        truncate_from: Option<u64>,
        entries: &[ReplicatedEntry],
    ) -> crate::failures::Result<String>;

    fn flush_log(&mut self, through_index: u64) -> crate::failures::Result<String>;

    fn persist_commit(&mut self, through_index: u64) -> crate::failures::Result<String>;

    fn persist_snapshot(
        &mut self,
        snapshot: &ReplicaSnapshot,
        suffix_retention: SuffixRetention,
        retained: &ReplicaRetainedState<'_>,
    ) -> crate::failures::Result<String>;
}

pub trait ReplicaTransportEffects {
    /// Send one round: the consecutive `Send` effects between two ordering barriers (any other
    /// effect). Envelopes to distinct peers go out concurrently and each peer's envelopes in their
    /// order, so the round ends within one transport timeout however many peers fail; the Iroh
    /// transport also ends a peer's part at its dial bound when the peer never completes its dial.
    fn send_round<'a>(&'a mut self, envelopes: &'a [&'a ReplicaMessageEnvelope]) -> ReplicaSendRoundFuture<'a>;
}

/// The replica an election timer is armed for: its planned term and role, and whether the event
/// that armed it was the election timeout itself. A follower re-arms its election timer on every
/// leader message; a time port that randomizes the delay draws a new one only when the previous
/// timer fired or the term or role changed since its last draw, and otherwise keeps the drawn
/// delay, so its entropy use follows elections rather than the heartbeat rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElectionArm {
    pub term: u64,
    pub role: ReplicaRole,
    pub is_after_timeout: bool,
}

pub trait ReplicaTimeEffects {
    fn arm_election_timer(&mut self, timer_ref: &str, arm: ElectionArm) -> crate::failures::Result<String>;

    fn arm_heartbeat_timer(&mut self) -> crate::failures::Result<String>;
}

pub trait ReplicaApplicationEffects {
    fn restore_snapshot(&mut self, snapshot: &ReplicaSnapshot) -> crate::failures::Result<String>;

    fn apply_committed(&mut self, entries: &[ReplicatedEntry]) -> crate::failures::Result<String>;
}

pub trait ReplicaControlEffects {
    fn proposal_outcome(
        &mut self,
        request_ref: &str,
        disposition: ProposalDisposition,
        committed_index: Option<u64>,
    ) -> crate::failures::Result<String>;

    fn read_outcome(
        &mut self,
        request_ref: &str,
        mode: crate::fabric_consistency::ReadMode,
        disposition: ReadDisposition,
        observed_index: u64,
    ) -> crate::failures::Result<String>;

    fn lifecycle_changed(&mut self, lifecycle: ReplicaLifecycle) -> crate::failures::Result<String>;
}

pub trait LiveReplicaEffectPorts:
    ReplicaDurabilityEffects
    + ReplicaTransportEffects
    + ReplicaTimeEffects
    + ReplicaApplicationEffects
    + ReplicaControlEffects
{
}

impl<T> LiveReplicaEffectPorts for T where T: ReplicaDurabilityEffects
        + ReplicaTransportEffects
        + ReplicaTimeEffects
        + ReplicaApplicationEffects
        + ReplicaControlEffects
{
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
