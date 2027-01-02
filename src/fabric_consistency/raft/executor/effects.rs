use std::future::Future;

use super::*;

/// One result per envelope of a send round, in the round's order.
pub type ReplicaSendRoundFuture<'a> =
    std::pin::Pin<Box<dyn Future<Output = Vec<crate::failures::Result<String>>> + Send + 'a>>;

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

pub(super) fn requires_durable_intent(effect: &ReplicaEffect) -> bool {
    matches!(
        effect,
        ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. }
            | ReplicaEffect::RestoreApplicationSnapshot { .. }
            | ReplicaEffect::ApplyCommitted { .. }
    )
}

/// Execute one ordering-barrier effect. Sends never come here: they run as a round.
pub(super) fn execute_effect<P: LiveReplicaEffectPorts>(
    ports: &mut P,
    effect: &ReplicaEffect,
    intent: HardStateRecovery,
    planned: &ReplicaState,
    is_after_timeout: bool,
) -> crate::failures::Result<String> {
    match effect {
        ReplicaEffect::PersistHardState {
            term,
            voted_for,
            is_recovery_required,
        } => ports.persist_hard_state(
            *term,
            voted_for.as_deref(),
            HardStateRecovery::from(intent.is_required() || *is_recovery_required),
        ),
        ReplicaEffect::PersistRebuildMarker { rebuild } => ports.persist_rebuild_marker(*rebuild),
        ReplicaEffect::PersistEntries { truncate_from, entries } => ports.persist_entries(*truncate_from, entries),
        ReplicaEffect::FlushLog { through_index } => ports.flush_log(*through_index),
        ReplicaEffect::PersistCommit { through_index } => ports.persist_commit(*through_index),
        ReplicaEffect::PersistSnapshot {
            snapshot,
            is_suffix_retained,
        } => ports.persist_snapshot(
            snapshot,
            SuffixRetention::from(*is_suffix_retained),
            &ReplicaRetainedState::after(planned, snapshot),
        ),
        ReplicaEffect::Send { .. } => {
            Err(crate::failures::Failure::invalid_harness("live Raft send effects execute only within a send round"))
        }
        ReplicaEffect::ArmElectionTimer { timer_ref } => ports.arm_election_timer(timer_ref, ElectionArm {
            term: planned.current_term,
            role: planned.role,
            is_after_timeout,
        }),
        ReplicaEffect::ArmHeartbeatTimer => ports.arm_heartbeat_timer(),
        ReplicaEffect::RestoreApplicationSnapshot { snapshot } => ports.restore_snapshot(snapshot),
        ReplicaEffect::ApplyCommitted { entries } => ports.apply_committed(entries),
        ReplicaEffect::ProposalOutcome {
            request_ref,
            disposition,
            committed_index,
        } => ports.proposal_outcome(request_ref, *disposition, *committed_index),
        ReplicaEffect::ReadOutcome {
            request_ref,
            mode,
            disposition,
            observed_index,
        } => ports.read_outcome(request_ref, *mode, *disposition, *observed_index),
        ReplicaEffect::LifecycleChanged { lifecycle } => ports.lifecycle_changed(*lifecycle),
    }
}

pub(super) fn effect_kind(effect: &ReplicaEffect) -> ReplicaEffectKind {
    match effect {
        ReplicaEffect::PersistHardState { .. } => ReplicaEffectKind::PersistHardState,
        ReplicaEffect::PersistRebuildMarker { .. } => ReplicaEffectKind::PersistRebuildMarker,
        ReplicaEffect::PersistEntries { .. } => ReplicaEffectKind::PersistEntries,
        ReplicaEffect::FlushLog { .. } => ReplicaEffectKind::FlushLog,
        ReplicaEffect::PersistCommit { .. } => ReplicaEffectKind::PersistCommit,
        ReplicaEffect::PersistSnapshot { .. } => ReplicaEffectKind::PersistSnapshot,
        ReplicaEffect::Send { .. } => ReplicaEffectKind::Send,
        ReplicaEffect::ArmElectionTimer { .. } => ReplicaEffectKind::ArmElectionTimer,
        ReplicaEffect::ArmHeartbeatTimer => ReplicaEffectKind::ArmHeartbeatTimer,
        ReplicaEffect::RestoreApplicationSnapshot { .. } => ReplicaEffectKind::RestoreApplicationSnapshot,
        ReplicaEffect::ApplyCommitted { .. } => ReplicaEffectKind::ApplyCommitted,
        ReplicaEffect::ProposalOutcome { .. } => ReplicaEffectKind::ProposalOutcome,
        ReplicaEffect::ReadOutcome { .. } => ReplicaEffectKind::ReadOutcome,
        ReplicaEffect::LifecycleChanged { .. } => ReplicaEffectKind::LifecycleChanged,
    }
}

#[cfg(test)]
#[test]
fn transport_failure_diagnostic_is_bounded_at_a_utf8_boundary() {
    let error = crate::failures::Failure::invalid_harness("界".repeat(512));
    let diagnostic = bounded_transport_diagnostic(&error);
    assert!(diagnostic.len() <= 512);
    assert!(error.to_string().starts_with(&diagnostic));
    assert!(diagnostic.ends_with('界'));
}
pub(super) fn bounded_transport_diagnostic(error: &crate::failures::Failure) -> String {
    const MAX_BYTES: usize = 512;
    let mut diagnostic = error.to_string();
    let mut end = diagnostic.len().min(MAX_BYTES);
    while !diagnostic.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    diagnostic.truncate(end);
    diagnostic
}

pub(super) fn quarantine(state: &ReplicaState) -> ReplicaState {
    let mut retained = state.clone();
    retained.role = ReplicaRole::Follower;
    retained.lifecycle = ReplicaLifecycle::Stopped;
    retained.leader_id = None;
    retained.votes_received.clear();
    retained.pending_reads.clear();
    retained.next_index.clear();
    retained.match_index.clear();
    retained.quorum_confirmed_term = None;
    retained.quorum_contact = None;
    retained.is_leader_contact_fresh = false;
    retained.pre_vote = None;
    retained.rejoin = ReplicaRejoin::Recovering(RecoveryRound {
        round_ref: retained.active_election_timer_ref.clone(),
        fence_term: None,
        peers: std::collections::BTreeMap::new(),
    });
    debug_assert_eq!(retained.role, ReplicaRole::Follower);
    debug_assert_eq!(retained.lifecycle, ReplicaLifecycle::Stopped);
    retained
}
