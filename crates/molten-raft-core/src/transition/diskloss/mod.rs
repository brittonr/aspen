//! The rebuild of a member with no durable Raft state it can vouch for.
//!
//! A member that starts over an empty Raft namespace cannot tell a fresh cohort's first start from
//! a replaced disk, and a naive restart on a replaced disk is unsafe: the member could vote again
//! in a term its lost incarnation voted in, and with an empty log it could help elect a leader that
//! lacks an entry its lost acknowledgement helped commit. Every empty start therefore rebuilds:
//!
//! 1. **Floor:** grants no vote or pre-vote, starts no election and acknowledges nothing, until
//!    every other voter has answered its `RecoveryQuery`. A peer's term never decreases, and the
//!    lost incarnation voted or acknowledged only for a peer whose term was at least that term, so
//!    the highest report bounds every term it acted in. Reports from a majority-intersecting subset
//!    do not: in five voters a candidate holding the lost vote in its tally can be the peer left
//!    out. Every member, rebuilding or not, answers such a query with its term and log extent.
//! 2. **Fresh cohort:** when no report shows a log entry or snapshot, nothing was ever committed
//!    with a lost acknowledgement, so the member is a voter at once: in its own term when the floor
//!    is 0 (no peer ever left term 0, so the lost incarnation voted for no one else), otherwise at
//!    `max(floor, term) + 1` with no vote. A cohort whose members all start empty elects normally.
//! 3. **Fence:** otherwise it durably moves to `max(floor, term) + 1` with no vote, and queries
//!    every peer at that term so an older leader steps down. It then follows leaders of the fence
//!    term or later as an ordinary follower; each was elected without it, so each holds every
//!    committed entry.
//! 4. **Admission:** once its commit index covers an entry of a term at or above the fence, its log
//!    holds every entry its lost acknowledgements helped commit, and it votes again, only in terms
//!    above the floor.
//!
//! Vote and pre-vote requests reach a rebuilding member only through [`refuse_vote`], the one place
//! a rebuild meets election handling; its election timeout re-queries ([`retry`]) and never opens a
//! pre-vote round. `verification/tla/AspenRaftDiskLoss.tla` checks this protocol, its
//! deadlock freedom and its seeded mutants.
// r[impl molten.consensus.disk_loss_rebuild]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod fence;
pub(super) mod notice;

use super::*;

/// Put `state` into the floor phase of a rebuild started for `cause`, whose queries carry
/// `round_ref`. The shell plans [`ReplicaEffect::PersistRebuildMarker`] before any message; a
/// round ref must be unique to the process start, so a report from an earlier rebuild of this
/// member is never taken as a report made after the loss.
// r[impl molten.consensus.disk_loss_rebuild_entry]
pub fn begin_rebuild(
    state: &ReplicaState,
    cause: RebuildCause,
    round_ref: String,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaState> {
    crate::denial::refs::validate_labelled_content_ref(
        &round_ref,
        crate::denial::refs::FieldLabel("Raft rebuild round ref"),
    )?;
    let mut next = state.clone();
    enter(&mut next, cause, round_ref);
    validation::validate_replica_state(&next, identity)?;
    Ok(next)
}

/// Whether the commit index covers an entry of `fence_term` or later: the log then holds every
/// entry committed before that term, at lower indices (leader completeness of its leader, which was
/// elected without this member's vote).
pub fn is_rebuild_caught_up(state: &ReplicaState, fence_term: u64) -> bool {
    state.snapshot.as_ref().is_some_and(|snapshot| snapshot.last_included_term >= fence_term)
        || state.log.iter().any(|entry| entry.index <= state.commit_index && entry.term >= fence_term)
}

fn enter(state: &mut ReplicaState, cause: RebuildCause, round_ref: String) {
    state.rejoin = ReplicaRejoin::Rebuilding(Rebuild::starting(cause, round_ref));
    state.role = ReplicaRole::Follower;
    state.leader_id = None;
    state.is_leader_contact_fresh = false;
    state.pre_vote = None;
    state.votes_received.clear();
    state.next_index.clear();
    state.match_index.clear();
    state.pending_reads.clear();
    state.quorum_confirmed_term = None;
    state.quorum_contact = None;
}

/// A message reaching a rebuilding member, after the ordinary higher-term observation.
pub(super) fn dispatch(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    let ReplicaRejoin::Rebuilding(rebuild) = &transition.next.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("rebuild dispatch requires a rebuilding member"));
    };
    match rebuild.fence_term() {
        None => floor(transition, from, message),
        Some(fence_term) => fenced(transition, from, message, fence_term),
    }
}

/// Floor phase: only this round's reports advance it; queries are answered, votes refused.
fn floor(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        message @ Message::RecoveryReport { .. } => fence::observe_report(transition, from, message),
        message @ Message::RecoveryQuery { .. } => fence::answer(transition, from, message),
        message @ (Message::RequestVote { .. } | Message::PreVote { .. }) => refuse_vote(transition, from, message),
        Message::VoteResponse { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendEntries { .. }
        | Message::AppendResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::InstallSnapshot { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => Ok(()),
    }
}

/// Fenced phase: an ordinary follower of leaders at or above the fence (the ordinary term check
/// refuses older ones), still refusing every vote; admitted once caught up.
fn fenced(
    transition: &mut MessagePlan<'_>,
    from: String,
    message: Message,
    fence_term: u64,
) -> crate::denial::Result<()> {
    match message {
        message @ (Message::AppendEntries { .. } | Message::InstallSnapshot { .. } | Message::ReadProbe { .. }) => {
            super::message::dispatch(transition, from, message)?;
            admit_if_caught_up(transition, fence_term);
            Ok(())
        }
        message @ Message::RecoveryQuery { .. } => fence::answer(transition, from, message),
        message @ (Message::RequestVote { .. } | Message::PreVote { .. }) => refuse_vote(transition, from, message),
        Message::RecoveryReport { .. }
        | Message::VoteResponse { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendResponse { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => Ok(()),
    }
}

/// A vote or pre-vote request at a rebuilding member gets the ordinary handler's refusal: each
/// grants only as a voter (`election::handle_request_vote` and the pre-vote grant path both check).
fn refuse_vote(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    super::message::dispatch(transition, from, message)
}

/// An election timeout of a rebuilding member: query again (the unreported peers before the
/// fence, every peer at the fence term after it), or admit a caught-up member. Never a campaign.
pub(super) fn retry(
    state: &ReplicaState,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    let ReplicaRejoin::Rebuilding(rebuild) = &state.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("rebuild retry requires a rebuilding member"));
    };
    let fence_term = rebuild.fence_term();
    let mut transition = MessagePlan {
        next: state.clone(),
        effects: Vec::with_capacity(state.membership.voters.len().saturating_add(1)),
        persist_hard_state: false,
        identity,
        dynamic_payload: elastic::DynamicMessagePayload::default(),
    };
    match fence_term {
        None if fence::is_floor_complete(&transition.next) => fence::complete_floor(&mut transition)?,
        None => fence::query_unreported(&mut transition)?,
        Some(fence_term) if is_rebuild_caught_up(state, fence_term) => admit(&mut transition),
        Some(_) => fence::query_every_peer(&mut transition)?,
    }
    let timer = support::arm_election_timer(&mut transition.next, identity)?;
    transition.effects.push(timer);
    debug_assert_eq!(transition.next.role, ReplicaRole::Follower);
    debug_assert!(!transition.effects.is_empty());
    finish_message(transition)
}

/// Admit a caught-up member in this step when its effect bound leaves room for the marker clear;
/// otherwise its next message or timeout admits it.
fn admit_if_caught_up(transition: &mut MessagePlan<'_>, fence_term: u64) {
    let planned = transition.effects.len().saturating_add(usize::from(transition.persist_hard_state));
    if is_rebuild_caught_up(&transition.next, fence_term) && planned < transition.next.profile.max_effects_per_step {
        admit(transition);
    }
}

/// The member votes again (only in terms above every term its lost incarnation acted in) and
/// clears its durable marker, after any hard state this step persists.
fn admit(transition: &mut MessagePlan<'_>) {
    transition.next.rejoin = ReplicaRejoin::Voter;
    transition.effects.push(ReplicaEffect::PersistRebuildMarker { rebuild: None });
}

/// Whether every other voter in the authoritative committed configuration `C_auth` has reported.
pub(in crate::transition) fn is_floor_complete(state: &ReplicaState) -> bool {
    fence::is_floor_complete(state)
}

/// Complete a floor phase once every other voter in `C_auth` has reported.
pub(in crate::transition) fn complete_floor(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    fence::complete_floor(transition)
}

/// Every other voter in the authoritative committed configuration `C_auth`.
pub(super) fn floor_peers(state: &ReplicaState) -> Vec<String> {
    match state.engine_profile {
        EngineProfile::Static(_) => support::peers(state),
        EngineProfile::Dynamic => state.dynamic_membership.as_ref().map_or_else(
            || support::peers(state),
            |dynamic| {
                dynamic
                    .committed_config()
                    .voting_members()
                    .into_iter()
                    .filter(|peer| peer != &state.node_id)
                    .collect()
            },
        ),
    }
}

/// A rebuilding member is a follower; its round ref is canonical, its floor reports name peers,
/// and its fence term is positive and no newer than its term.
pub(super) fn validate(state: &ReplicaState) -> crate::denial::Result<()> {
    let ReplicaRejoin::Rebuilding(rebuild) = &state.rejoin else {
        return Ok(());
    };
    crate::denial::refs::validate_labelled_content_ref(
        &rebuild.round_ref,
        crate::denial::refs::FieldLabel("Raft rebuild round ref"),
    )?;
    if state.leader_id.is_some() && rebuild.fence_term().is_none() {
        return Err(crate::denial::ReplicaError::Denied("a Raft member before its rebuild fence follows no leader"));
    }
    let peers = floor_peers(state);
    debug_assert!(!rebuild.round_ref.is_empty());
    debug_assert!(state.leader_id.is_none() || rebuild.fence_term().is_some());
    match &rebuild.phase {
        RebuildPhase::Floor { reports, .. } if reports.keys().any(|peer| !peers.contains(peer)) => {
            Err(crate::denial::ReplicaError::Denied("Raft rebuild floor report names no peer"))
        }
        RebuildPhase::Fenced { fence_term } if *fence_term == INITIAL_TERM || *fence_term > state.current_term => {
            Err(crate::denial::ReplicaError::Denied("Raft rebuild fence term is outside the replica's terms"))
        }
        RebuildPhase::Floor { .. } | RebuildPhase::Fenced { .. } => Ok(()),
    }
}
