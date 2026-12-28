#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) mod poll;
pub(super) mod quorum;

use super::*;

pub(super) struct VoteRequestInput {
    pub from: String,
    pub term: u64,
    pub candidate_id: String,
    pub last_log_index: u64,
    pub last_log_term: u64,
}

pub(super) struct VoteResponseInput {
    pub from: String,
    pub term: u64,
    pub voter_id: String,
    pub is_granted: bool,
    pub config_epoch: u64,
}

/// Why a live timer event no longer drives the replica it reached.
///
/// Timer tasks deliver through an asynchronous queue, so an event armed before a role change or a
/// timer reset can still arrive after it. Such an event is benign: its transition keeps the state
/// and plans no effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleTimerEvent {
    /// An election timeout whose token a later arm superseded.
    SupersededElectionTimer,
    /// An election timeout reaching a leader, whose heartbeat timer replaced the election timer.
    ElectionTimeoutAtLeader,
    /// A heartbeat tick reaching a replica that no longer leads.
    HeartbeatAtNonLeader,
}

/// Classify a timer event that no longer applies to `state`; `None` for every other event.
// r[impl molten.consensus.raft_timer_lifecycle_safety]
pub fn stale_timer_event(state: &ReplicaState, event: &ReplicaEvent) -> Option<StaleTimerEvent> {
    match event {
        ReplicaEvent::ElectionTimeout { timer_ref } => stale_timeout(state, timer_ref),
        ReplicaEvent::HeartbeatTimeout if state.role != ReplicaRole::Leader => {
            Some(StaleTimerEvent::HeartbeatAtNonLeader)
        }
        _ => None,
    }
}

fn stale_timeout(state: &ReplicaState, timer_ref: &str) -> Option<StaleTimerEvent> {
    if timer_ref != state.active_election_timer_ref {
        return Some(StaleTimerEvent::SupersededElectionTimer);
    }
    (state.role == ReplicaRole::Leader).then_some(StaleTimerEvent::ElectionTimeoutAtLeader)
}

// r[impl molten.consensus.raft_timer_lifecycle_safety]
pub(super) fn handle_timeout(
    state: &ReplicaState,
    timer_ref: String,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    crate::denial::refs::validate_labelled_content_ref(&timer_ref, "Raft election timer ref")?;
    if stale_timeout(state, &timer_ref).is_some() {
        return finish(state.clone(), Vec::new());
    }
    if matches!(state.rejoin, ReplicaRejoin::Recovering(_)) {
        return rejoin::retry(state, identity);
    }
    // r[impl molten.consensus.disk_loss_rebuild]
    if matches!(state.rejoin, ReplicaRejoin::Rebuilding(_)) {
        return diskloss::retry(state, identity);
    }
    if !state.member_role.may_initiate_election() {
        let mut next = state.clone();
        let timer = support::arm_election_timer(&mut next, identity)?;
        return finish(next, vec![timer]);
    }
    poll::begin(state, identity)
}

/// Start a real election once a quorum granted the pre-vote: the term after the current one, a
/// vote for itself persisted before any `RequestVote` leaves (the plan's hard-state write), and a
/// fresh election timer, which `finish_message` arms because the term changed.
// r[impl molten.consensus.raft_pre_vote]
pub(super) fn begin_campaign(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    if !transition.next.member_role.may_initiate_election() {
        return Err(crate::denial::ReplicaError::Denied(
            "non-voter or witness Raft member cannot initiate an election campaign",
        ));
    }
    let next = &mut transition.next;
    next.current_term = next
        .current_term
        .checked_add(NEXT_TERM_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft term overflow"))?;
    if matches!(next.rejoin, ReplicaRejoin::VoteFenced { .. }) {
        next.rejoin = ReplicaRejoin::Voter;
    }
    next.role = ReplicaRole::Candidate;
    next.voted_for = Some(next.node_id.clone());
    next.leader_id = None;
    next.is_leader_contact_fresh = false;
    next.pre_vote = None;
    next.votes_received.clear();
    next.votes_received.insert(next.node_id.clone());
    if let Some(dynamic) = next.dynamic_membership.as_mut() {
        let round_id = format!("term:{}", next.current_term);
        let _ = dynamic.rounds_mut().open_round(
            crate::reconfig::QuorumRoundKind::RequestVote,
            round_id,
            next.current_term,
            [next.node_id.clone()],
        );
    }
    next.pending_reads.clear();
    next.next_index.clear();
    next.match_index.clear();
    next.quorum_confirmed_term = None;
    next.quorum_contact = None;
    transition.persist_hard_state = true;
    for voter in support::peers(&transition.next) {
        let next = &transition.next;
        transition.effects.push(support::send_effect(next, voter, Message::RequestVote {
            term: next.current_term,
            candidate_id: next.node_id.clone(),
            last_log_index: support::last_log_index(next),
            last_log_term: support::last_log_term(next),
            config_epoch: next.membership.config_epoch,
            fencing_epoch: next.profile.fencing_epoch,
        }));
    }
    Ok(())
}

// r[impl molten.consensus.raft_timer_lifecycle_safety]
// r[impl molten.consensus.raft_pending_read_reprobe]
pub(super) fn handle_heartbeat_timeout(state: &ReplicaState) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    if stale_timer_event(state, &ReplicaEvent::HeartbeatTimeout).is_some() {
        return finish(state.clone(), Vec::new());
    }
    let mut next = state.clone();
    // r[impl molten.consensus.raft_leader_quorum_contact]
    quorum::tick(&mut next)?;
    let mut effects = support::append_effects_for_all(&next)?;
    // The pending reads' repeated probes take what the step's effect bound leaves after the
    // appends and the heartbeat timer.
    let budget = next.profile.max_effects_per_step.saturating_sub(effects.len().saturating_add(1));
    effects.extend(super::client::reprobe_pending_reads(&next, budget));
    effects.push(ReplicaEffect::ArmHeartbeatTimer);
    finish(next, effects)
}

pub(super) fn handle_request_vote(
    transition: &mut MessagePlan<'_>,
    input: VoteRequestInput,
) -> crate::denial::Result<()> {
    if input.term < transition.next.current_term {
        transition.effects.push(support::send_effect(
            &transition.next,
            input.from,
            support::vote_response(&transition.next, false),
        ));
        return Ok(());
    }
    let can_vote = transition.next.member_role.counts_for_quorum()
        && transition.next.voted_for.as_deref().is_none_or(|voted_for| voted_for == input.candidate_id);
    let is_up_to_date =
        support::candidate_log_is_up_to_date(&transition.next, input.last_log_index, input.last_log_term);
    let is_granted = matches!(transition.next.rejoin, ReplicaRejoin::Voter) && can_vote && is_up_to_date;
    if is_granted {
        if transition.next.voted_for.as_deref() != Some(input.candidate_id.as_str()) {
            transition.next.voted_for = Some(input.candidate_id);
            transition.persist_hard_state = true;
        }
        transition.next.role = ReplicaRole::Follower;
        transition.next.leader_id = None;
        transition.next.votes_received.clear();
        transition.next.pending_reads.clear();
        transition.next.quorum_confirmed_term = None;
        transition.next.quorum_contact = None;
        transition.next.is_leader_contact_fresh = false;
        transition.next.pre_vote = None;
    }
    transition.effects.push(support::send_effect(
        &transition.next,
        input.from,
        support::vote_response(&transition.next, is_granted),
    ));
    if is_granted {
        let timer_effect = support::arm_election_timer(&mut transition.next, transition.identity)?;
        transition.effects.push(timer_effect);
    }
    Ok(())
}

pub(super) fn handle_vote_response(
    transition: &mut MessagePlan<'_>,
    input: VoteResponseInput,
) -> crate::denial::Result<()> {
    if input.term < transition.next.current_term || transition.next.role != ReplicaRole::Candidate {
        return Ok(());
    }
    if input.voter_id != input.from {
        return Err(crate::denial::ReplicaError::Denied("Raft vote response voter does not match its sender"));
    }
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    if transition.next.engine_profile.is_dynamic()
        && (input.config_epoch != transition.next.membership.config_epoch
            || !transition.next.membership.voters.contains(&input.voter_id))
    {
        return Ok(());
    }
    if input.is_granted {
        transition.next.votes_received.insert(input.voter_id);
    }
    if transition.next.votes_received.len() >= transition.next.membership.quorum_count() {
        become_leader(transition)?;
    }
    Ok(())
}

fn become_leader(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    let next_log_index = support::last_log_index(&transition.next)
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft next log index overflow"))?;
    transition.next.role = ReplicaRole::Leader;
    transition.next.leader_id = Some(transition.next.node_id.clone());
    transition.next.quorum_confirmed_term = Some(transition.next.current_term);
    transition.next.next_index.clear();
    transition.next.match_index.clear();
    quorum::begin(&mut transition.next);
    for voter in support::peers(&transition.next) {
        transition.next.next_index.insert(voter, next_log_index);
    }
    append_leader_noop(transition, next_log_index);
    transition
        .next
        .match_index
        .insert(transition.next.node_id.clone(), support::last_log_index(&transition.next));
    transition.effects.extend(support::append_effects_for_all(&transition.next)?);
    transition.effects.push(ReplicaEffect::ArmHeartbeatTimer);
    Ok(())
}

/// Append the new leader's current-term no-op (Raft §5.4.2 and §8), durably before any append
/// carries it, so the leader commits an entry of its own term, and with it every older entry it
/// holds, without waiting for a client write. A leader whose log is at its bound appends none, as
/// it would refuse a proposal; its first client entry after compaction then serves the same
/// purpose.
// r[impl molten.consensus.raft_replication_and_recovery_liveness]
fn append_leader_noop(transition: &mut MessagePlan<'_>, index: u64) {
    if transition.next.log.len() >= transition.next.profile.max_log_entries {
        return;
    }
    let noop = ReplicatedEntry::leader_noop(index, transition.next.current_term);
    transition.next.log.push(noop.clone());
    transition.effects.push(ReplicaEffect::PersistEntries {
        truncate_from: None,
        entries: vec![noop],
    });
    transition.effects.push(ReplicaEffect::FlushLog { through_index: index });
}

/// Raft §3.10 leadership transfer: ask the current leader to hand leadership to `target_id`.
///
/// If `target_id` already holds every entry through `last_log_index`, immediately emit
/// [`Message::TimeoutNow`] to `target_id`; otherwise emit catch-up replication to `target_id`
/// first so a follow-up transfer finds it caught up.
pub(super) fn handle_transfer_leadership(
    state: &ReplicaState,
    target_id: String,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    crate::denial::refs::validate_identifier(&target_id, "Raft leadership transfer target")?;
    if state.role != ReplicaRole::Leader {
        return Err(crate::denial::ReplicaError::Denied("only the current leader can transfer leadership"));
    }
    if target_id == state.node_id || !state.membership.voters.contains(&target_id) {
        return Err(crate::denial::ReplicaError::Denied("Raft leadership transfer target must be a peer voter"));
    }
    let last_index = support::last_log_index(state);
    let target_match = state.match_index.get(&target_id).copied().unwrap_or(0);
    let effect = if target_match >= last_index {
        support::send_effect(state, target_id, Message::TimeoutNow {
            term: state.current_term,
            leader_id: state.node_id.clone(),
            config_epoch: state.membership.config_epoch,
            fencing_epoch: state.profile.fencing_epoch,
        })
    } else {
        support::append_effect_for(state, target_id)?
    };
    finish(state.clone(), vec![effect])
}

/// Raft §3.10 `TimeoutNow`: an up-to-date follower receiving `TimeoutNow` from its current-term
/// leader starts a real campaign immediately, bypassing Pre-Vote (§9.6). Stale terms, non-leader
/// senders, non-followers, and rebuilding/recovering members ignore the request.
pub(super) fn handle_timeout_now(
    transition: &mut MessagePlan<'_>,
    from: String,
    term: u64,
    leader_id: String,
) -> crate::denial::Result<()> {
    if !transition.next.member_role.may_initiate_election() {
        return Ok(());
    }
    if term != transition.next.current_term || from != leader_id || transition.next.role != ReplicaRole::Follower {
        return Ok(());
    }
    if !matches!(transition.next.rejoin, ReplicaRejoin::Voter | ReplicaRejoin::VoteFenced { .. }) {
        return Ok(());
    }
    begin_campaign(transition)
}
