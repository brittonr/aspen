//! Fail-closed detection of a member that lost acknowledged state.
//!
//! A member that acknowledged index `m` to the leader of term `T` holds that entry for as long as
//! it stays in `T`: only that leader sends it entries in `T`, and the leader's log only grows. So a
//! current failed append whose reported last index is below the follower's match index means the
//! follower lost acknowledged state. The leader stops counting that acknowledgement and tells the
//! follower, which checks the claim against its own log: a member that holds the entry ignores it,
//! so a healthy member is never moved into a rebuild.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Leader side, for a failed append the leader has not superseded: a reported last index below
/// the follower's match index drops that match index and sends [`Message::RebuildRequired`].
// r[impl molten.consensus.disk_loss_rebuild_entry]
pub(in crate::transition) fn observe_failed_append(
    transition: &mut MessagePlan<'_>,
    follower: &str,
    reported_last_index: u64,
) {
    let acknowledged_index = transition.next.match_index.get(follower).copied().unwrap_or(INITIAL_COMMIT_INDEX);
    if reported_last_index >= acknowledged_index {
        return;
    }
    transition.next.match_index.insert(follower.to_owned(), INITIAL_COMMIT_INDEX);
    let Some(acknowledged_term) = support::term_at(&transition.next, acknowledged_index) else {
        return;
    };
    let state = &transition.next;
    let notice = Message::RebuildRequired {
        term: state.current_term,
        leader_id: state.node_id.clone(),
        acknowledged_index,
        acknowledged_term,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    };
    transition.effects.push(support::send_effect(state, follower.to_owned(), notice));
    debug_assert!(reported_last_index < acknowledged_index);
    debug_assert_eq!(transition.next.match_index.get(follower).copied(), Some(INITIAL_COMMIT_INDEX));
}

#[derive(Clone, Copy)]
pub(in crate::transition) struct RebuildAlert {
    pub(in crate::transition) term: u64,
    pub(in crate::transition) acknowledged_index: u64,
    pub(in crate::transition) acknowledged_term: u64,
}

/// Member side: enter a rebuild only when the notice is of the current term and the member's log
/// and snapshot lack the acknowledged entry.
// r[impl molten.consensus.disk_loss_rebuild_entry]
pub(in crate::transition) fn receive(
    transition: &mut MessagePlan<'_>,
    alert: RebuildAlert,
) -> crate::denial::Result<()> {
    if alert.term != transition.next.current_term {
        return Ok(());
    }
    if transition.next.role == ReplicaRole::Leader {
        return Err(crate::denial::ReplicaError::Denied("Raft observed two leaders in one term"));
    }
    if holds(&transition.next, LogPosition {
        index: alert.acknowledged_index,
        term: alert.acknowledged_term,
    }) {
        return Ok(());
    }
    let round_ref = transition.identity.recovery_barrier_ref(&transition.next.active_election_timer_ref, alert.term)?;
    super::enter(&mut transition.next, RebuildCause::Detected, round_ref);
    transition.effects.insert(0, ReplicaEffect::PersistRebuildMarker {
        rebuild: Some(RebuildCause::Detected),
    });
    debug_assert!(matches!(transition.next.rejoin, ReplicaRejoin::Rebuilding(_)));
    debug_assert_eq!(transition.next.role, ReplicaRole::Follower);
    Ok(())
}

/// Whether the member holds the entry at `position`, or compacted it into its snapshot.
fn holds(state: &ReplicaState, position: LogPosition) -> bool {
    support::term_at(state, position.index) == Some(position.term)
        || state.snapshot.as_ref().is_some_and(|snapshot| position.index < snapshot.last_included_index)
}

/// Shape of a notice, independent of any receiver: a positive acknowledged index, and an
/// acknowledged term that is positive and no newer than the notice.
pub(in crate::transition) fn validate_shape(message: &Message) -> crate::denial::Result<()> {
    let Message::RebuildRequired {
        term,
        acknowledged_index,
        acknowledged_term,
        ..
    } = message
    else {
        return Ok(());
    };
    if *acknowledged_index == INITIAL_COMMIT_INDEX || *acknowledged_term == INITIAL_TERM || acknowledged_term > term {
        return Err(crate::denial::ReplicaError::Denied("Raft rebuild notice names no acknowledged entry"));
    }
    Ok(())
}
