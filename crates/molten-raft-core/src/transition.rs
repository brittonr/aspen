//! The deterministic replica transition function.
//!
//! [`apply_replica_event`] validates the state, plans one step, and validates the planned state and
//! its effect bound. Identical inputs and identity port always yield identical next states and
//! effect plans; a refused step plans nothing.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod client;
mod diskloss;
#[path = "transition/dynamic.rs"]
mod elastic;
mod election;
mod message;
mod rejoin;
mod support;
mod validation;
pub mod wire;

pub use diskloss::begin_rebuild;
pub use diskloss::is_rebuild_caught_up;
pub use elastic::has_committed_in_current_term;
pub use election::StaleTimerEvent;
pub use election::quorum::acknowledgement_window;
pub use election::quorum::is_cut_off_leader;
pub use election::stale_timer_event;

use crate::model::*;

/// A message step under construction: the state it mutates, the effects it plans, and whether the
/// term or vote changed so the hard state must be persisted first.
pub(crate) struct MessagePlan<'a> {
    pub next: ReplicaState,
    pub effects: Vec<ReplicaEffect>,
    pub persist_hard_state: bool,
    pub identity: &'a dyn crate::identity::ReplicaIdentity,
    pub dynamic_payload: elastic::DynamicMessagePayload,
}

// r[impl molten.fabric_consistency.live_raft]
// r[impl molten.fabric_consistency.group_isolation]
pub fn apply_replica_event(
    state: &ReplicaState,
    event: ReplicaEvent,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    validation::validate_replica_state(state, identity)?;
    let transition = match event {
        ReplicaEvent::ElectionTimeout { timer_ref } => election::handle_timeout(state, timer_ref, identity)?,
        ReplicaEvent::HeartbeatTimeout => election::handle_heartbeat_timeout(state)?,
        ReplicaEvent::Message { envelope } => handle_message(state, envelope, identity)?,
        ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref,
        } => client::handle_proposal(state, client::ProposalInput {
            request_ref,
            command_ref,
            command_schema_ref,
        })?,
        ReplicaEvent::Read { request_ref, mode } => client::handle_read(state, request_ref, mode)?,
        ReplicaEvent::CreateSnapshot { application_state_ref } => {
            client::handle_create_snapshot(state, application_state_ref, identity)?
        }
        ReplicaEvent::BeginDrain => client::handle_begin_drain(state)?,
        ReplicaEvent::Stop => client::handle_stop(state)?,
        ReplicaEvent::LeaderContactLapsed => election::poll::handle_lapse(state)?,
        ReplicaEvent::TransferLeadership { target_id } => {
            election::handoff::handle_transfer_leadership(state, target_id)?
        }
        ReplicaEvent::ProposeConfigChange {
            request_ref,
            change,
            config_ref,
        } => elastic::handle_propose_config_change(state, elastic::ConfigChangeProposal {
            request_ref,
            change,
            config_ref,
        })?,
        ReplicaEvent::DynamicMessage {
            envelope,
            config_entries,
            snapshot_config,
        } => elastic::handle_dynamic_message(
            state,
            envelope,
            config_entries,
            snapshot_config.map(|boundary| *boundary),
            identity,
        )?,
        ReplicaEvent::AdvanceRebuildConfig { proof } => {
            elastic::handle_advance_rebuild_config(state, *proof, identity)?
        }
    };
    validation::validate(&transition, identity)?;
    debug_assert_eq!(transition.next.node_id, state.node_id);
    debug_assert!(transition.effects.len() <= state.profile.max_effects_per_step);
    Ok(transition)
}

fn handle_message(
    state: &ReplicaState,
    envelope: ReplicaMessageEnvelope,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    handle_message_with_payload(state, envelope, elastic::DynamicMessagePayload::default(), identity)
}

pub(super) fn handle_message_with_payload(
    state: &ReplicaState,
    envelope: ReplicaMessageEnvelope,
    dynamic_payload: elastic::DynamicMessagePayload,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    validation::ingress::validate_message_envelope(state, &envelope)?;
    let message = envelope.message;
    let mut transition = MessagePlan {
        next: state.clone(),
        effects: Vec::new(),
        persist_hard_state: false,
        identity,
        dynamic_payload,
    };
    // r[impl molten.consensus.raft_pre_vote]
    // A pre-vote's term is one a pre-candidate asks about, not one any replica holds.
    if !message.is_pre_vote() {
        observe_higher_term(&mut transition, message.term());
    }
    if let ReplicaRejoin::VoteFenced { through_term } = transition.next.rejoin
        && transition.next.current_term > through_term
    {
        transition.next.rejoin = ReplicaRejoin::Voter;
    }
    // r[impl molten.consensus.disk_loss_rebuild]
    if matches!(transition.next.rejoin, ReplicaRejoin::Rebuilding(_)) {
        diskloss::dispatch(&mut transition, envelope.from, message)?;
        return finish_message(transition);
    }
    if !matches!(transition.next.rejoin, ReplicaRejoin::Voter)
        && !matches!(
            message,
            Message::RecoveryQuery { .. }
                | Message::RecoveryReport { .. }
                | Message::RequestVote { .. }
                | Message::PreVote { .. }
                | Message::PreVoteResponse { .. }
        )
    {
        return finish_message(transition);
    }
    election::quorum::record(&mut transition.next, &envelope.from, &message);
    message::dispatch(&mut transition, envelope.from, message)?;
    debug_assert_eq!(transition.next.node_id, state.node_id);
    debug_assert!(transition.next.current_term >= state.current_term);
    finish_message(transition)
}

fn observe_higher_term(transition: &mut MessagePlan<'_>, term: u64) {
    if term <= transition.next.current_term {
        return;
    }
    transition.next.current_term = term;
    transition.next.voted_for = None;
    transition.next.role = ReplicaRole::Follower;
    transition.next.leader_id = None;
    transition.next.votes_received.clear();
    transition.next.next_index.clear();
    transition.next.match_index.clear();
    transition.next.pending_reads.clear();
    transition.next.quorum_confirmed_term = None;
    transition.next.quorum_contact = None;
    transition.next.is_leader_contact_fresh = false;
    transition.next.pre_vote = None;
    if let ReplicaRejoin::Recovering(round) = &mut transition.next.rejoin
        && round.fence_term.is_some()
    {
        round.fence_term = None;
        round.peers.clear();
    }
    transition.persist_hard_state = true;
    debug_assert_eq!(transition.next.current_term, term);
    debug_assert_eq!(transition.next.role, ReplicaRole::Follower);
}

fn finish_message(mut transition: MessagePlan<'_>) -> crate::denial::Result<ReplicaTransition> {
    let current_timer_ref = support::election_timer_ref(&transition.next, transition.identity)?;
    if transition.next.active_election_timer_ref != current_timer_ref {
        let timer_effect = support::arm_election_timer(&mut transition.next, transition.identity)?;
        transition.effects.push(timer_effect);
    }
    if transition.persist_hard_state {
        transition.effects.insert(0, ReplicaEffect::PersistHardState {
            term: transition.next.current_term,
            voted_for: transition.next.voted_for.clone(),
            is_recovery_required: matches!(transition.next.rejoin, ReplicaRejoin::Recovering(_)),
        });
    }
    finish(transition.next, transition.effects)
}

pub(crate) fn finish(next: ReplicaState, effects: Vec<ReplicaEffect>) -> crate::denial::Result<ReplicaTransition> {
    Ok(ReplicaTransition { next, effects })
}

/// Validate a state recovered from durable storage before the replica runs on it.
pub fn validate_recovered_replica_state(
    state: &ReplicaState,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<()> {
    validation::validate_replica_state(state, identity)
}

#[derive(Clone, Copy)]
pub(crate) struct RetentionWindow(pub(crate) u64);

/// The highest applied index outside the duplicate-request window ending at `applied`.
pub(crate) const fn request_window_floor(applied: u64, window: RetentionWindow) -> u64 {
    applied.saturating_sub(window.0)
}

/// Record newly applied requests, then keep exactly the refs committed in (last_applied - W,
/// last_applied]. The result depends only on the applied log prefix, never on local snapshot
/// timing. A leader no-op is no request, so it is never recorded.
// r[impl molten.consensus.bounded_request_dedup]
pub fn record_completed_requests<'a>(state: &mut ReplicaState, entries: impl IntoIterator<Item = &'a ReplicatedEntry>) {
    for entry in entries.into_iter().filter(|entry| !entry.is_leader_noop()) {
        state.completed_requests.insert(entry.request_ref.clone(), entry.index);
    }
    let floor = request_window_floor(state.last_applied, RetentionWindow(state.profile.request_retention_entries));
    state.completed_requests.retain(|_request_ref, index| *index > floor);
}

/// Whether a running voter retains at least its profile's snapshot threshold of applied entries, so
/// its hosting service should issue `ReplicaEvent::CreateSnapshot`.
// r[impl molten.consensus.snapshot_threshold]
pub fn is_snapshot_due(state: &ReplicaState) -> bool {
    let boundary = state.snapshot.as_ref().map_or(INITIAL_COMMIT_INDEX, |snapshot| snapshot.last_included_index);
    let retained_applied = state.last_applied.saturating_sub(boundary);
    state.lifecycle == ReplicaLifecycle::Running
        && matches!(state.rejoin, ReplicaRejoin::Voter)
        && u64::try_from(state.profile.snapshot_threshold_entries).is_ok_and(|threshold| retained_applied >= threshold)
}
