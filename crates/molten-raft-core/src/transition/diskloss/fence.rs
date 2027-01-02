//! The floor and what follows it: one post-loss report from every other voter, then admission at
//! once when no report shows a log, or a durable move above the highest reported term.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// No entry has this index, so a report answering it carries the reporter's term and log extent and
/// no entries.
const TERM_ONLY_FROM_INDEX: u64 = u64::MAX;
/// The last log index a report carries when the reporter holds no entry and no snapshot.
const EMPTY_LAST_LOG_INDEX: u64 = 0;

/// A rebuilding member answers a rebuild's term-only query truthfully, with its term and log
/// extent. A storage-fault recovery query asks for log evidence, which a rebuilding member's
/// partial log is not, so it gets no answer.
// r[impl molten.consensus.disk_loss_rebuild]
pub(super) fn answer(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    let Message::RecoveryQuery {
        round_ref, from_index, ..
    } = message
    else {
        return Err(crate::denial::ReplicaError::Denied("expected a recovery query"));
    };
    if from_index != TERM_ONLY_FROM_INDEX {
        return Ok(());
    }
    rejoin::report(transition, rejoin::RecoveryReportTarget {
        to: from,
        round_ref,
        from_index,
    })
}

/// Record one report of this round; the last missing one completes the floor.
// r[impl molten.consensus.disk_loss_rebuild]
pub(super) fn observe_report(
    transition: &mut MessagePlan<'_>,
    from: String,
    message: Message,
) -> crate::denial::Result<()> {
    // Typed simulation ingress must pass the same validation as live wire ingress.
    crate::transition::wire::validate_envelope(
        &ReplicaMessageEnvelope {
            group_binding_ref: transition.next.profile.group_binding_ref.clone(),
            service_generation: transition.next.profile.service_generation,
            from: from.clone(),
            to: transition.next.node_id.clone(),
            message: message.clone(),
        },
        transition.identity,
    )?;
    let Message::RecoveryReport {
        term,
        round_ref,
        last_log_index,
        snapshot,
        ..
    } = message
    else {
        return Err(crate::denial::ReplicaError::Denied("expected a recovery report"));
    };
    let expected_peers = super::floor_peers(&transition.next);
    let ReplicaRejoin::Rebuilding(rebuild) = &mut transition.next.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("a floor report requires a rebuilding member"));
    };
    let RebuildPhase::Floor {
        reports,
        has_peer_entries,
    } = &mut rebuild.phase
    else {
        return Ok(());
    };
    if rebuild.round_ref != round_ref || !expected_peers.contains(&from) {
        return Ok(());
    }
    let reported = reports.entry(from).or_insert(term);
    *reported = (*reported).max(term);
    *has_peer_entries |= last_log_index != EMPTY_LAST_LOG_INDEX || snapshot.is_some();
    debug_assert!(reports.values().all(|reported_term| *reported_term >= INITIAL_TERM));
    debug_assert!(!expected_peers.is_empty());
    if !is_floor_complete(&transition.next) {
        return Ok(());
    }
    complete_floor(transition)
}

/// Whether every other voter in `C_auth` has reported in this floor phase.
pub(super) fn is_floor_complete(state: &ReplicaState) -> bool {
    let ReplicaRejoin::Rebuilding(rebuild) = &state.rejoin else {
        return false;
    };
    match &rebuild.phase {
        RebuildPhase::Floor { reports, .. } => super::floor_peers(state).iter().all(|peer| reports.contains_key(peer)),
        RebuildPhase::Fenced { .. } => false,
    }
}

/// Every other voter reported: admit at once when none holds a log entry or snapshot, otherwise
/// fence above the floor.
pub(super) fn complete_floor(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    let ReplicaRejoin::Rebuilding(rebuild) = &transition.next.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("a floor requires a rebuilding member"));
    };
    let RebuildPhase::Floor {
        reports,
        has_peer_entries,
    } = &rebuild.phase
    else {
        return Err(crate::denial::ReplicaError::Denied("a floor requires the floor phase"));
    };
    let floor = reports.values().copied().max().unwrap_or(INITIAL_TERM);
    if *has_peer_entries {
        lift_above_floor(transition, floor)
    } else {
        admit_fresh(transition, floor)
    }
}

/// One term above both the floor and the member's own term.
fn above(state: &ReplicaState, floor: u64) -> crate::denial::Result<u64> {
    floor
        .max(state.current_term)
        .checked_add(NEXT_TERM_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft rebuild fence term overflow"))
}

/// Move durably to `term` with no vote, as a follower of no leader yet.
fn move_to(state: &mut ReplicaState, term: u64) {
    state.current_term = term;
    state.voted_for = None;
    state.role = ReplicaRole::Follower;
    state.leader_id = None;
}

/// No peer holds a log entry or snapshot, so no entry was ever committed: the member is a voter
/// now. A floor of 0 means no peer ever left term 0, so its lost incarnation voted for no one else
/// and it keeps its term; otherwise it moves above the floor first, durably and with no vote.
// r[impl molten.consensus.disk_loss_rebuild]
fn admit_fresh(transition: &mut MessagePlan<'_>, floor: u64) -> crate::denial::Result<()> {
    if floor != INITIAL_TERM || transition.next.current_term != INITIAL_TERM {
        let term = above(&transition.next, floor)?;
        move_to(&mut transition.next, term);
        transition.persist_hard_state = true;
    }
    super::admit(transition);
    Ok(())
}

/// Move durably to one term above the floor with no vote, and query every peer at that term so a
/// leader of an older term steps down.
fn lift_above_floor(transition: &mut MessagePlan<'_>, floor: u64) -> crate::denial::Result<()> {
    let fence_term = above(&transition.next, floor)?;
    move_to(&mut transition.next, fence_term);
    let ReplicaRejoin::Rebuilding(rebuild) = &mut transition.next.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("a fence requires a rebuilding member"));
    };
    rebuild.phase = RebuildPhase::Fenced { fence_term };
    transition.persist_hard_state = true;
    query_every_peer(transition)
}

/// Query each peer whose report this round still lacks.
pub(super) fn query_unreported(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    let ReplicaRejoin::Rebuilding(rebuild) = &transition.next.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("a floor query requires a rebuilding member"));
    };
    let RebuildPhase::Floor { reports, .. } = &rebuild.phase else {
        return Err(crate::denial::ReplicaError::Denied("a floor query requires the floor phase"));
    };
    let unreported = super::floor_peers(&transition.next)
        .into_iter()
        .filter(|peer| !reports.contains_key(peer))
        .collect::<Vec<_>>();
    for peer in unreported {
        let effect = query(&transition.next, peer)?;
        transition.effects.push(effect);
    }
    Ok(())
}

/// Query every peer at the member's term: after the fence, the barrier that ends older terms.
pub(super) fn query_every_peer(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    for peer in super::floor_peers(&transition.next) {
        let effect = query(&transition.next, peer)?;
        transition.effects.push(effect);
    }
    Ok(())
}

fn query(state: &ReplicaState, peer: String) -> crate::denial::Result<ReplicaEffect> {
    let ReplicaRejoin::Rebuilding(rebuild) = &state.rejoin else {
        return Err(crate::denial::ReplicaError::Denied("a rebuild query requires a rebuilding member"));
    };
    Ok(support::send_effect(state, peer, Message::RecoveryQuery {
        term: state.current_term,
        requester_id: state.node_id.clone(),
        round_ref: rebuild.round_ref.clone(),
        from_index: TERM_ONLY_FROM_INDEX,
        is_barrier: false,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    }))
}
