use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The ref the replica's election timer carries at its current term and sequence.
pub(super) fn election_timer_ref(
    state: &ReplicaState,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<String> {
    election_timer_ref_at(state, state.election_timer_sequence, identity)
}

fn election_timer_ref_at(
    state: &ReplicaState,
    sequence: u64,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<String> {
    Ok(identity.election_timer_ref(&crate::identity::ElectionTimer {
        group_binding_ref: &state.profile.group_binding_ref,
        node_id: &state.node_id,
        service_generation: state.profile.service_generation,
        term: state.current_term,
        sequence,
    })?)
}

pub(super) fn arm_election_timer(
    state: &mut ReplicaState,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaEffect> {
    let sequence = state
        .election_timer_sequence
        .checked_add(NEXT_ELECTION_TIMER_SEQUENCE_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft election timer sequence overflow"))?;
    let timer_ref = election_timer_ref_at(state, sequence, identity)?;
    state.election_timer_sequence = sequence;
    state.active_election_timer_ref.clone_from(&timer_ref);
    Ok(ReplicaEffect::ArmElectionTimer { timer_ref })
}

pub(super) fn snapshot_ref(
    snapshot: &ReplicaSnapshot,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<String> {
    Ok(identity.snapshot_ref(snapshot)?)
}

pub(super) fn append_effects_for_all(state: &ReplicaState) -> crate::denial::Result<Vec<ReplicaEffect>> {
    replication_peers(state).into_iter().map(|peer| append_effect_for(state, peer)).collect()
}

pub(super) fn append_effect_for(state: &ReplicaState, peer: String) -> crate::denial::Result<ReplicaEffect> {
    let next_index = state
        .next_index
        .get(&peer)
        .copied()
        .or_else(|| state.learners.get(&peer).map(|progress| progress.next_index))
        .unwrap_or(INITIAL_LOG_INDEX);
    if let Some(snapshot) = &state.snapshot
        && next_index <= snapshot.last_included_index
    {
        return Ok(send_effect(state, peer, Message::InstallSnapshot {
            term: state.current_term,
            leader_id: state.node_id.clone(),
            snapshot: Box::new(snapshot.clone()),
            config_epoch: state.membership.config_epoch,
            fencing_epoch: state.profile.fencing_epoch,
        }));
    }
    let prev_log_index = next_index
        .checked_sub(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Denied("Raft next index is below the initial log index"))?;
    let prev_log_term = term_at(state, prev_log_index).unwrap_or(0);
    let entries: Vec<ReplicatedEntry> = state
        .log
        .iter()
        .filter(|entry| entry.index >= next_index)
        .take(state.profile.max_message_entries)
        .cloned()
        .collect();
    debug_assert_eq!(prev_log_index.saturating_add(NEXT_LOG_INDEX_STEP), next_index);
    debug_assert!(entries.len() <= state.profile.max_message_entries);
    Ok(send_effect(state, peer, Message::AppendEntries {
        term: state.current_term,
        leader_id: state.node_id.clone(),
        prev_log_index,
        prev_log_term,
        entries,
        leader_commit: state.commit_index,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    }))
}

pub(super) fn send_effect(state: &ReplicaState, to: String, message: Message) -> ReplicaEffect {
    ReplicaEffect::Send {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: state.profile.group_binding_ref.clone(),
            service_generation: state.profile.service_generation,
            from: state.node_id.clone(),
            to,
            message,
        },
    }
}

pub(super) fn vote_response(state: &ReplicaState, is_granted: bool) -> Message {
    Message::VoteResponse {
        term: state.current_term,
        voter_id: state.node_id.clone(),
        granted: is_granted,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    }
}

#[derive(Clone, Copy)]
pub(super) struct AppendResponseFields {
    pub(super) is_success: bool,
    pub(super) request_prev_log_index: u64,
    pub(super) match_index: u64,
    pub(super) conflict_index: u64,
}

pub(super) fn append_response(state: &ReplicaState, fields: AppendResponseFields) -> Message {
    Message::AppendResponse {
        term: state.current_term,
        follower_id: state.node_id.clone(),
        success: fields.is_success,
        request_prev_log_index: fields.request_prev_log_index,
        match_index: fields.match_index,
        conflict_index: fields.conflict_index,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    }
}

pub(super) fn candidate_log_is_up_to_date(state: &ReplicaState, candidate: LogPosition) -> bool {
    candidate.term > last_log_term(state)
        || (candidate.term == last_log_term(state) && candidate.index >= last_log_index(state))
}

pub(super) fn previous_log_matches(state: &ReplicaState, previous: LogPosition) -> bool {
    term_at(state, previous.index) == Some(previous.term)
}

pub(super) fn term_at(state: &ReplicaState, index: u64) -> Option<u64> {
    if index == 0 {
        return Some(0);
    }
    if let Some(snapshot) = &state.snapshot
        && snapshot.last_included_index == index
    {
        return Some(snapshot.last_included_term);
    }
    state.log.iter().find(|entry| entry.index == index).map(|entry| entry.term)
}

pub(super) fn last_log_index(state: &ReplicaState) -> u64 {
    state
        .log
        .last()
        .map_or_else(|| state.snapshot.as_ref().map_or(0, |snapshot| snapshot.last_included_index), |entry| entry.index)
}

pub(super) fn last_log_term(state: &ReplicaState) -> u64 {
    state
        .log
        .last()
        .map_or_else(|| state.snapshot.as_ref().map_or(0, |snapshot| snapshot.last_included_term), |entry| entry.term)
}

/// Whether this leader's commit index covers every index an earlier leader may have committed.
///
/// Every committed entry is in the leader's log (leader completeness), so the commit index covers
/// them once a current-term entry commits (Raft §5.4.2, dissertation §6.4) or once the commit index
/// reaches the last entry the leader holds.
pub(super) fn is_commit_index_current(state: &ReplicaState) -> bool {
    term_at(state, state.commit_index) == Some(state.current_term) || state.commit_index >= last_log_index(state)
}

pub(super) fn next_conflict_index(state: &ReplicaState) -> crate::denial::Result<u64> {
    last_log_index(state)
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft conflict index overflow"))
}

#[derive(Clone, Copy)]
pub(super) struct IndexRange {
    pub(super) exclusive_start: u64,
    pub(super) inclusive_end: u64,
}

pub(super) fn entries_in_range(state: &ReplicaState, range: IndexRange) -> Vec<ReplicatedEntry> {
    state
        .log
        .iter()
        .filter(|entry| entry.index > range.exclusive_start && entry.index <= range.inclusive_end)
        .cloned()
        .collect()
}

pub(super) fn match_index_for(state: &ReplicaState, voter: &str) -> u64 {
    if voter == state.node_id {
        return last_log_index(state);
    }
    state.match_index.get(voter).copied().unwrap_or(0)
}

pub(super) fn peers(state: &ReplicaState) -> Vec<String> {
    state.membership.voters.iter().filter(|voter| *voter != &state.node_id).cloned().collect()
}

/// All replication targets for a leader: voting peers plus non-voting learners in dynamic mode.
pub(super) fn replication_peers(state: &ReplicaState) -> Vec<String> {
    let mut targets = peers(state);
    if state.engine_profile.is_dynamic() {
        for learner in state.learners.keys() {
            if learner != &state.node_id && !targets.contains(learner) {
                targets.push(learner.clone());
            }
        }
        targets.sort();
    }
    targets
}
