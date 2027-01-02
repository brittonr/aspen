//! A leader's contact with a quorum: whether a majority acknowledged its term within one election
//! timeout.
//!
//! A leader has no clock but its heartbeat timer, so contact is counted in heartbeats. Votes that
//! elected it and every current-term append, read or snapshot response from a peer record that
//! peer at the leader's heartbeat count. The leader is cut off once, with itself, no quorum of
//! voters acknowledged within the last [`acknowledgement_window`] heartbeats. A cut-off leader
//! refuses new linearizable reads as retryable instead of starting reads it cannot complete. It
//! still appends every proposal at its next index: the consensus fast path has already given the
//! command that position, so hosts refuse writes before proposing them. The leader keeps its role
//! and term, so the first acknowledgements from a returning quorum restore contact. Refusing a read
//! is always safe, and the record changes no protocol message.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Heartbeats in one election timeout of the admitted profile: the election minimum rounded up to
/// whole heartbeats. Start admission holds `0 < heartbeat_ticks < election_min_ticks`.
pub fn acknowledgement_window(profile: &ReplicaProfile) -> u64 {
    profile.election_min_ticks.div_ceil(profile.heartbeat_ticks.max(1))
}

/// Whether `state` leads its current term cut off from a quorum: no quorum of voters, counting
/// itself, acknowledged its term within the last [`acknowledgement_window`] heartbeats.
///
/// An acknowledgement recorded at heartbeat `h` counts through heartbeat `h + window`, so contact
/// ends only after at least one whole election timeout without a quorum of acknowledgements, and at
/// most one heartbeat later.
// r[impl molten.consensus.raft_leader_quorum_contact]
pub fn is_cut_off_leader(state: &ReplicaState) -> bool {
    if state.role != ReplicaRole::Leader {
        return false;
    }
    let Some(contact) = current(state) else {
        return true;
    };
    let window = acknowledgement_window(&state.profile);
    let recent = contact.acknowledged.values().filter(|at| contact.heartbeats.saturating_sub(**at) <= window).count();
    let self_vote = usize::from(state.membership.voters.contains(&state.node_id));
    recent.saturating_add(self_vote) < state.membership.quorum_count()
}

/// The contact record of the term `state` is in, if it has one.
fn current(state: &ReplicaState) -> Option<&QuorumContact> {
    state.quorum_contact.as_ref().filter(|contact| contact.term == state.current_term)
}

/// Open the new leader's record: each voter whose vote elected it acknowledged its term now.
pub(super) fn begin(next: &mut ReplicaState) {
    let acknowledged = next
        .votes_received
        .iter()
        .filter(|voter| **voter != next.node_id)
        .map(|voter| (voter.clone(), 0))
        .collect();
    next.quorum_contact = Some(QuorumContact {
        term: next.current_term,
        heartbeats: 0,
        acknowledged,
    });
}

/// Count one heartbeat of the leader's term.
pub(super) fn tick(next: &mut ReplicaState) -> crate::denial::Result<()> {
    let term = next.current_term;
    if let Some(contact) = next.quorum_contact.as_mut().filter(|contact| contact.term == term) {
        contact.heartbeats = contact
            .heartbeats
            .checked_add(1)
            .ok_or(crate::denial::ReplicaError::Overflow("Raft leader heartbeat count overflow"))?;
    }
    Ok(())
}

/// Record `from`'s acknowledgement of the leader's term, when `message` is a current-term response
/// to it. Ingress validation admits only voters other than this replica as senders.
pub(in crate::transition) fn record(next: &mut ReplicaState, from: &str, message: &Message) {
    let is_response = matches!(
        message,
        Message::AppendResponse { .. } | Message::ReadAcknowledgement { .. } | Message::SnapshotResponse { .. }
    );
    if !is_response || next.role != ReplicaRole::Leader || message.term() != next.current_term {
        return;
    }
    if next.engine_profile.is_dynamic()
        && (message.config_epoch() != next.membership.config_epoch
            || !next.membership.voters.iter().any(|voter| voter == from))
    {
        return;
    }
    let term = next.current_term;
    debug_assert_eq!(next.role, ReplicaRole::Leader);
    debug_assert_eq!(message.term(), term);
    if let Some(contact) = next.quorum_contact.as_mut().filter(|contact| contact.term == term) {
        let heartbeats = contact.heartbeats;
        contact.acknowledged.insert(from.to_owned(), heartbeats);
    }
}

/// A contact record names only peers, at heartbeats the leader has taken.
pub(in crate::transition) fn validate(state: &ReplicaState) -> crate::denial::Result<()> {
    let Some(contact) = &state.quorum_contact else {
        return Ok(());
    };
    let is_valid = contact.term <= state.current_term
        && contact.acknowledged.iter().all(|(peer, at)| {
            *peer != state.node_id && state.membership.voters.contains(peer) && *at <= contact.heartbeats
        });
    if !is_valid {
        return Err(crate::denial::ReplicaError::Denied("Raft quorum contact names a non-peer or a future heartbeat"));
    }
    Ok(())
}
