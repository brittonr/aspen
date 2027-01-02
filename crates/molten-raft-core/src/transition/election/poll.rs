//! Pre-vote and leader stickiness (Raft dissertation §9.6).
//!
//! A voter whose election timer fires does not raise its term. It becomes a pre-candidate: it opens
//! a [`PreVoteRound`] for the term after its current one and asks every other voter whether it
//! would vote for it there. Only a quorum of grants, its own included, starts a real election
//! ([`super::begin_campaign`]). Opening, answering and closing a round persist nothing: the term,
//! the vote and the log stay as they were, and the round itself is volatile.
//!
//! A voter grants a pre-vote only when it could vote in that term (it is neither recovering nor
//! rebuilding after a disk loss, and a vote fence has passed), its vote there is still free for the
//! pre-candidate as a vote request would judge it (the term is not below its own, and in its own
//! term it voted for no one else), the pre-candidate's log is at least as up to date as its own,
//! and it does not hold a fresh leader:
//! - a follower holds one while it heard from the leader of its current term since its election
//!   timer last fired and no lapse was reported ([`ReplicaState::is_leader_contact_fresh`]). The
//!   shell arms every election timer for at least the profile's minimum election timeout, so a
//!   voter that grants has not heard from a current leader within that timeout. A pre-vote from the
//!   leader it follows is not refused for that leader's sake: asking proves it no longer leads;
//! - a leader holds itself while it has quorum contact. A leader cut off from a quorum
//!   ([`super::quorum::is_cut_off_leader`]) has not heard from a majority within an election
//!   timeout, so it judges a pre-vote on the log alone, as a follower whose timer fired would. It
//!   keeps its role and term until a real election's higher term reaches it;
//! - a candidate holds none.
//!
//! A cut-off leader's followers judge by their own contact: one that still receives the cut-off
//! leader's appends keeps refusing, so a group in which every quorum needs such a follower elects
//! no one until that follower's link to the leader also fails or the leader regains contact. Any
//! symmetric partition or stopped member leaves the majority side free to elect.
//!
//! A response counts only toward the open round it names (term and round ref): a response to an
//! earlier round, or one arriving after the round closed, is ignored.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(in crate::transition) struct PreVoteRequestInput {
    pub from: String,
    pub term: u64,
    pub candidate_id: String,
    pub round_ref: String,
    pub last_log_index: u64,
    pub last_log_term: u64,
}

pub(in crate::transition) struct PreVoteResponseInput {
    pub from: String,
    pub term: u64,
    pub voter_id: String,
    pub round_ref: String,
    pub is_granted: bool,
    pub config_epoch: u64,
}

/// Open a pre-vote round: the election timeout of a running voter that is neither recovering nor
/// rebuilding (each of those re-queries its peers instead).
// r[impl molten.consensus.raft_pre_vote]
pub(super) fn begin(
    state: &ReplicaState,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    let term = state
        .current_term
        .checked_add(NEXT_TERM_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft pre-vote term overflow"))?;
    let mut next = state.clone();
    next.role = ReplicaRole::Follower;
    next.leader_id = None;
    next.is_leader_contact_fresh = false;
    next.votes_received.clear();
    next.pending_reads.clear();
    let timer = support::arm_election_timer(&mut next, identity)?;
    let round_ref = next.active_election_timer_ref.clone();
    next.pre_vote = Some(PreVoteRound {
        term,
        round_ref: round_ref.clone(),
        grants: alloc::collections::BTreeSet::from([next.node_id.clone()]),
    });
    if let Some(dynamic) = next.dynamic_membership.as_mut() {
        let _ = dynamic
            .rounds_mut()
            .open_round(crate::reconfig::QuorumRoundKind::PreVote, round_ref.clone(), term, [next.node_id.clone()]);
    }
    let mut effects = Vec::with_capacity(next.membership.voters.len());
    for voter in support::peers(&next) {
        effects.push(support::send_effect(&next, voter, Message::PreVote {
            term,
            candidate_id: next.node_id.clone(),
            round_ref: round_ref.clone(),
            last_log_index: support::last_log_index(&next),
            last_log_term: support::last_log_term(&next),
            config_epoch: next.membership.config_epoch,
            fencing_epoch: next.profile.fencing_epoch,
        }));
    }
    effects.push(timer);
    debug_assert!(next.pre_vote.is_some());
    debug_assert_eq!(next.role, ReplicaRole::Follower);
    finish(next, effects)
}

/// Answer a pre-vote. Neither granting nor refusing changes the voter's state.
// r[impl molten.consensus.raft_pre_vote]
// r[impl molten.consensus.raft_leader_stickiness]
pub(in crate::transition) fn handle_request(transition: &mut MessagePlan<'_>, input: PreVoteRequestInput) {
    let state = &transition.next;
    let is_granted = state.member_role.counts_for_quorum()
        && can_vote_in(state, input.term)
        && is_vote_free_for(state, input.term, &input.candidate_id)
        && !holds_fresh_leader(state, &input.candidate_id)
        && support::candidate_log_is_up_to_date(state, LogPosition {
            index: input.last_log_index,
            term: input.last_log_term,
        });
    transition.effects.push(support::send_effect(state, input.from, Message::PreVoteResponse {
        term: input.term,
        voter_id: state.node_id.clone(),
        round_ref: input.round_ref,
        granted: is_granted,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    }));
}

/// Count a grant toward the open round it names; a quorum starts the real election.
// r[impl molten.consensus.raft_pre_vote]
pub(in crate::transition) fn handle_response(
    transition: &mut MessagePlan<'_>,
    input: PreVoteResponseInput,
) -> crate::denial::Result<()> {
    if input.voter_id != input.from {
        return Err(crate::denial::ReplicaError::Denied("Raft pre-vote response voter does not match its sender"));
    }
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    if transition.next.engine_profile.is_dynamic()
        && (input.config_epoch != transition.next.membership.config_epoch
            || !transition.next.membership.voters.contains(&input.voter_id))
    {
        return Ok(());
    }
    let quorum = transition.next.membership.quorum_count();
    let Some(round) = transition.next.pre_vote.as_mut() else {
        return Ok(());
    };
    if round.term != input.term || round.round_ref != input.round_ref || !input.is_granted {
        return Ok(());
    }
    round.grants.insert(input.voter_id);
    if round.grants.len() < quorum {
        return Ok(());
    }
    debug_assert!(round.grants.len() >= quorum);
    debug_assert_eq!(round.term, input.term);
    super::begin_campaign(transition)
}

/// Record contact from the leader of the current term: stickiness holds again and any open round
/// closes, since the group has a leader.
// r[impl molten.consensus.raft_leader_stickiness]
pub(in crate::transition) fn observe_leader_contact(next: &mut ReplicaState) {
    next.is_leader_contact_fresh = true;
    next.pre_vote = None;
}

/// The shell reports that the minimum election timeout passed without leader contact.
// r[impl molten.consensus.raft_leader_stickiness]
pub(in crate::transition) fn handle_lapse(state: &ReplicaState) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    let mut next = state.clone();
    next.is_leader_contact_fresh = false;
    finish(next, Vec::new())
}

/// Whether `state` could cast a vote in `term`: a recovering participant never can, nor can a
/// member rebuilding after a disk loss before its admission, and a fenced voter only past its
/// fence.
// r[impl molten.consensus.disk_loss_rebuild]
fn can_vote_in(state: &ReplicaState, term: u64) -> bool {
    match state.rejoin {
        ReplicaRejoin::Voter => true,
        ReplicaRejoin::VoteFenced { through_term } => term > through_term,
        ReplicaRejoin::Recovering(_) | ReplicaRejoin::Rebuilding(_) => false,
    }
}

/// Whether `state`'s vote in `term` is still free for `candidate_id`, as a vote request would judge
/// it: never in a term below its own, and in its own term only if it voted for no one else.
fn is_vote_free_for(state: &ReplicaState, term: u64, candidate_id: &str) -> bool {
    match term.cmp(&state.current_term) {
        core::cmp::Ordering::Less => false,
        core::cmp::Ordering::Equal => state.voted_for.as_deref().is_none_or(|voted_for| voted_for == candidate_id),
        core::cmp::Ordering::Greater => true,
    }
}

/// Whether `state` holds a fresh leader other than `candidate_id`.
fn holds_fresh_leader(state: &ReplicaState, candidate_id: &str) -> bool {
    match state.role {
        ReplicaRole::Leader => !super::quorum::is_cut_off_leader(state),
        ReplicaRole::Follower => {
            state.is_leader_contact_fresh && state.leader_id.as_deref().is_some_and(|leader| leader != candidate_id)
        }
        ReplicaRole::Candidate => false,
    }
}

/// Leader contact is a follower's, of a known leader, with no round open; an open round belongs to
/// a running follower voter that is neither recovering nor rebuilding, asks about the next term,
/// and holds the grants of voters, its own included, short of a quorum.
pub(in crate::transition) fn validate(state: &ReplicaState) -> crate::denial::Result<()> {
    if state.is_leader_contact_fresh
        && (state.role != ReplicaRole::Follower || state.leader_id.is_none() || state.pre_vote.is_some())
    {
        return Err(crate::denial::ReplicaError::Denied("Raft leader contact is held outside a known follower"));
    }
    let Some(round) = &state.pre_vote else {
        return Ok(());
    };
    validation::validate_content_ref(&round.round_ref, crate::denial::refs::FieldLabel("Raft pre-vote round ref"))?;
    let is_valid = state.role == ReplicaRole::Follower
        && state.leader_id.is_none()
        && matches!(state.rejoin, ReplicaRejoin::Voter | ReplicaRejoin::VoteFenced { .. })
        && state.current_term.checked_add(NEXT_TERM_STEP) == Some(round.term)
        && round.grants.contains(&state.node_id)
        && round.grants.iter().all(|voter| state.membership.voters.contains(voter))
        && round.grants.len() < state.membership.quorum_count();
    if !is_valid {
        return Err(crate::denial::ReplicaError::Denied("Raft pre-vote round is inconsistent with the replica"));
    }
    debug_assert_eq!(state.role, ReplicaRole::Follower);
    debug_assert!(round.grants.len() < state.membership.quorum_count());
    Ok(())
}
