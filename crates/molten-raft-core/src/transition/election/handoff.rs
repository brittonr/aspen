//! Raft §3.10 leadership transfer (`TransferLeadership` and `TimeoutNow`).

use super::*;

/// Raft §3.10 leadership transfer: ask the current leader to hand leadership to `target_id`.
///
/// If `target_id` already holds every entry through `last_log_index`, immediately emit
/// [`Message::TimeoutNow`] to `target_id`; otherwise emit catch-up replication to `target_id`
/// first so a follow-up transfer finds it caught up.
pub(in crate::transition) fn handle_transfer_leadership(
    state: &ReplicaState,
    target_id: alloc::string::String,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    crate::denial::refs::validate_identifier(
        &target_id,
        crate::denial::refs::FieldLabel("Raft leadership transfer target"),
    )?;
    if state.role != ReplicaRole::Leader {
        return Err(crate::denial::ReplicaError::Denied("only the current leader can transfer leadership"));
    }
    if target_id == state.node_id || !state.membership.voters.contains(&target_id) {
        return Err(crate::denial::ReplicaError::Denied("Raft leadership transfer target must be a peer voter"));
    }
    let last_index = support::last_log_index(state);
    let target_match = state.match_index.get(&target_id).copied().unwrap_or(0);
    debug_assert_eq!(state.role, ReplicaRole::Leader);
    debug_assert_ne!(target_id, state.node_id);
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
    finish(state.clone(), alloc::vec![effect])
}

pub(in crate::transition) struct TimeoutNowInput {
    pub(in crate::transition) from: alloc::string::String,
    pub(in crate::transition) term: u64,
    pub(in crate::transition) leader_id: alloc::string::String,
}

/// Raft §3.10 `TimeoutNow`: an up-to-date follower receiving `TimeoutNow` from its current-term
/// leader starts a real campaign immediately, bypassing Pre-Vote (§9.6). Stale terms, non-leader
/// senders, non-followers, and rebuilding/recovering members ignore the request.
pub(in crate::transition) fn handle_timeout_now(
    transition: &mut MessagePlan<'_>,
    input: TimeoutNowInput,
) -> crate::denial::Result<()> {
    if !transition.next.member_role.may_initiate_election() {
        return Ok(());
    }
    if input.term != transition.next.current_term
        || input.from != input.leader_id
        || transition.next.role != ReplicaRole::Follower
    {
        return Ok(());
    }
    if !matches!(transition.next.rejoin, ReplicaRejoin::Voter | ReplicaRejoin::VoteFenced { .. }) {
        return Ok(());
    }
    begin_campaign(transition)
}
