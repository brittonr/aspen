//! Dynamic state synchronization, stale quorum-round cancellation, log/snapshot hooks, and
//! removed-leader step-down for `live-raft-dynamic-v1`.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use super::super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Synchronize `ReplicaState` membership, role, and learner progress from `dynamic_membership`.
pub(in crate::transition) fn sync_state_from_dynamic(state: &mut ReplicaState) {
    let Some(dynamic) = state.dynamic_membership.as_ref() else {
        return;
    };
    state.membership = dynamic.active_config().to_static_membership();
    state.learners = dynamic.learner_tracker().progress.clone();
    state.member_role = match dynamic.role_of(&state.node_id) {
        Some(role) => role,
        None if dynamic.is_pending_self_removal(&state.node_id) => MemberRole::Voter,
        None => MemberRole::Learner,
    };
    let voters = &state.membership.voters;
    state.votes_received.retain(|voter| voters.contains(voter));
    if let Some(contact) = state.quorum_contact.as_mut() {
        contact.acknowledged.retain(|peer, _| *peer != state.node_id && voters.contains(peer));
    }
}

/// Cancel all in-flight quorum rounds (`PreVote`, `RequestVote`, `ReadProbe`, `QuorumContact`)
/// whenever a dynamic configuration changes via append, truncation, or snapshot installation.
pub(in crate::transition) fn cancel_stale_quorum_rounds(transition: &mut MessagePlan<'_>) {
    let remaining_budget = transition.next.profile.max_effects_per_step.saturating_sub(transition.effects.len());
    transition.effects.extend(cancel_stale_reads(&mut transition.next, remaining_budget));
    clear_stale_quorum_state(&mut transition.next);
    if transition.next.role == ReplicaRole::Candidate {
        transition.next.role = ReplicaRole::Follower;
    }
}

pub(super) fn cancel_stale_reads(state: &mut ReplicaState, max_outcomes: usize) -> Vec<ReplicaEffect> {
    let pending: Vec<PendingReplicaRead> = state.pending_reads.values().cloned().collect();
    state.pending_reads.clear();
    if let Some(dynamic) = state.dynamic_membership.as_mut() {
        let _cancelled = dynamic.rounds_mut().cancel_kind(crate::reconfig::QuorumRoundKind::ReadProbe);
    }
    let mut outcomes = Vec::with_capacity(pending.len().min(max_outcomes));
    for read in pending.into_iter().take(max_outcomes) {
        outcomes.push(ReplicaEffect::ReadOutcome {
            request_ref: read.request_ref,
            mode: ReadMode::Linearizable,
            disposition: ReadDisposition::Retryable,
            observed_index: state.last_applied,
        });
    }
    outcomes
}

pub(super) fn clear_stale_quorum_state(state: &mut ReplicaState) {
    state.pre_vote = None;
    state.votes_received.clear();
    state.quorum_confirmed_term = None;
    if let Some(contact) = state.quorum_contact.as_mut() {
        contact.acknowledged.clear();
    }
}

/// Apply dynamic commit bookkeeping after `commit_index` advances, stepping down a removed leader
/// immediately once the configuration entry removing it commits.
pub(in crate::transition) fn on_commit_advanced(transition: &mut MessagePlan<'_>) {
    if !transition.next.engine_profile.is_dynamic() {
        return;
    }
    let committed = transition
        .next
        .dynamic_membership
        .as_mut()
        .and_then(|dynamic| dynamic.advance_commit(transition.next.commit_index));
    if committed.is_some()
        && transition.next.role == ReplicaRole::Leader
        && transition
            .next
            .dynamic_membership
            .as_ref()
            .is_some_and(|dynamic| dynamic.role_of(&transition.next.node_id) != Some(MemberRole::Voter))
    {
        step_down_removed_leader(transition);
    }
    sync_state_from_dynamic(&mut transition.next);
    debug_assert!(transition.next.engine_profile.is_dynamic());
    debug_assert!(transition.next.commit_index >= transition.next.last_applied);
}

fn step_down_removed_leader(transition: &mut MessagePlan<'_>) {
    transition.next.role = ReplicaRole::Follower;
    transition.next.leader_id = None;
    transition.next.next_index.clear();
    transition.next.match_index.clear();
    transition.next.quorum_contact = None;
    transition.next.quorum_confirmed_term = None;
    transition.next.votes_received.clear();
    transition.next.pre_vote = None;
    transition.next.is_leader_contact_fresh = false;
    let remaining_budget = transition.next.profile.max_effects_per_step.saturating_sub(transition.effects.len());
    transition.effects.extend(cancel_stale_reads(&mut transition.next, remaining_budget));
}

/// Apply dynamic log truncation + newly appended configuration entries on a follower receiving
/// `AppendEntries`. Cancels stale quorum rounds whenever the effective `config_ref` changes.
pub(in crate::transition) fn on_follower_log_merged(
    transition: &mut MessagePlan<'_>,
    truncate_from: Option<u64>,
    appended: &[ReplicatedEntry],
) -> crate::denial::Result<()> {
    if !transition.next.engine_profile.is_dynamic() {
        if appended.iter().any(ReplicatedEntry::is_config_change) {
            return Err(crate::denial::ReplicaError::Denied(
                "static live Raft profile forbids dynamic configuration entries",
            ));
        }
        return Ok(());
    }
    let previous_ref = transition.next.membership.membership_ref.clone();
    let previous_epoch = transition.next.membership.config_epoch;
    let commit_index = transition.next.commit_index;

    if let Some(cut_from) = truncate_from {
        let keep_through = cut_from.saturating_sub(NEXT_LOG_INDEX_STEP);
        if let Some(dynamic) = transition.next.dynamic_membership.as_mut() {
            dynamic
                .truncate_suffix(crate::reconfig::TruncateSuffixBounds {
                    truncated_to_index: keep_through,
                    commit_index,
                })
                .map_err(super::reconfig_to_replica_error)?;
        }
    }

    let config_payloads = transition.dynamic_payload.config_entries.clone();
    for entry in appended.iter().filter(|entry| entry.is_config_change()) {
        let matched = config_payloads
            .iter()
            .find(|cfg| {
                cfg.log_index == entry.index && cfg.term == entry.term && cfg.config.config_ref == entry.command_ref
            })
            .cloned()
            .ok_or(crate::denial::ReplicaError::Denied(
                "dynamic Raft config entry requires verified MembershipConfig payload",
            ))?;
        if let Some(dynamic) = transition.next.dynamic_membership.as_mut() {
            dynamic.append_replicated_config(matched, commit_index).map_err(super::reconfig_to_replica_error)?;
        }
    }

    sync_state_from_dynamic(&mut transition.next);
    if transition.next.membership.membership_ref != previous_ref
        || transition.next.membership.config_epoch != previous_epoch
    {
        cancel_stale_quorum_rounds(transition);
    }
    debug_assert!(transition.next.engine_profile.is_dynamic());
    debug_assert_eq!(transition.next.commit_index, commit_index);
    Ok(())
}

/// Apply dynamic snapshot installation on a follower, reconstructing effective membership from the
/// snapshot boundary PLUS any retained log suffix configuration entries.
pub(in crate::transition) fn on_snapshot_installed(
    transition: &mut MessagePlan<'_>,
    snapshot: &ReplicaSnapshot,
    is_suffix_retained: bool,
) -> crate::denial::Result<()> {
    if !transition.next.engine_profile.is_dynamic() {
        return Ok(());
    }
    let boundary = transition.dynamic_payload.snapshot_config.clone().ok_or(crate::denial::ReplicaError::Denied(
        "dynamic Raft InstallSnapshot requires verified SnapshotConfigBoundary",
    ))?;
    let has_boundary_mismatch = boundary.last_included_index != snapshot.last_included_index
        || boundary.last_included_term != snapshot.last_included_term;
    let has_config_mismatch =
        boundary.config.config_epoch != snapshot.config_epoch || boundary.config.config_ref != snapshot.membership_ref;
    if has_boundary_mismatch || has_config_mismatch {
        return Err(crate::denial::ReplicaError::Denied(
            "dynamic Raft InstallSnapshot boundary disagrees with snapshot header",
        ));
    }
    let previous_ref = transition.next.membership.membership_ref.clone();
    let previous_epoch = transition.next.membership.config_epoch;
    let commit_index = transition.next.commit_index;
    if let Some(dynamic) = transition.next.dynamic_membership.as_mut() {
        let suffix_policy = if is_suffix_retained {
            crate::reconfig::SnapshotSuffixPolicy::RetainSuffix
        } else {
            crate::reconfig::SnapshotSuffixPolicy::DropSuffix
        };
        dynamic
            .install_snapshot(boundary, commit_index, suffix_policy)
            .map_err(super::reconfig_to_replica_error)?;
    }
    sync_state_from_dynamic(&mut transition.next);
    if transition.next.membership.membership_ref != previous_ref
        || transition.next.membership.config_epoch != previous_epoch
    {
        cancel_stale_quorum_rounds(transition);
    }
    debug_assert!(transition.next.engine_profile.is_dynamic());
    debug_assert!(transition.next.commit_index >= snapshot.last_included_index);
    Ok(())
}
