#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod progress;
mod suffix;

use super::*;

pub(super) struct AppendEntriesInput {
    pub from: String,
    pub term: u64,
    pub leader_id: String,
    pub prev_log_index: u64,
    pub prev_log_term: u64,
    pub entries: Vec<ReplicatedEntry>,
    pub leader_commit: u64,
}

pub(super) struct AppendResponseInput {
    pub from: String,
    pub term: u64,
    pub follower_id: String,
    pub is_success: bool,
    pub request_prev_log_index: u64,
    pub match_index: u64,
    pub conflict_index: u64,
    pub config_epoch: u64,
}

pub(super) fn handle_append_entries(
    transition: &mut MessagePlan<'_>,
    input: AppendEntriesInput,
) -> crate::denial::Result<()> {
    if input.term < transition.next.current_term {
        let last_index = support::last_log_index(&transition.next);
        return push_append_response(transition, &input.from, AppendAck {
            is_success: false,
            request_prev_log_index: input.prev_log_index,
            match_index: last_index,
        });
    }
    if transition.next.role == ReplicaRole::Leader && input.leader_id != transition.next.node_id {
        return Err(crate::denial::ReplicaError::Denied("Raft observed two leaders in one term"));
    }
    become_follower(transition, input.leader_id);
    if !support::previous_log_matches(&transition.next, LogPosition {
        index: input.prev_log_index,
        term: input.prev_log_term,
    }) {
        let last_index = support::last_log_index(&transition.next);
        push_append_response(transition, &input.from, AppendAck {
            is_success: false,
            request_prev_log_index: input.prev_log_index,
            match_index: last_index,
        })?;
        return arm_election_timer(transition);
    }

    // r[impl molten.consensus.raft_replication_and_recovery_liveness]
    // Resolve the conflicting suffix first: request refs are checked only against entries the
    // merge retains, never against uncommitted entries it is about to truncate.
    let first_change = suffix::first_changed_entry(&transition.next, &input.entries);
    let retained_before = first_change.and_then(|position| input.entries.get(position)).map(|entry| entry.index);
    validation::sequence::validate_incoming_entries(&transition.next, &validation::sequence::IncomingBatch {
        prev_log_index: input.prev_log_index,
        leader_term: input.term,
        entries: &input.entries,
        retained_before,
    })?;
    let merged = suffix::merge_entries(&mut transition.next, input.prev_log_index, input.entries, first_change)?;
    elastic::mirror::on_follower_log_merged(transition, merged.truncate_from, &merged.appended)?;
    push_log_effects(transition, merged.truncate_from, merged.appended);
    apply_leader_commit(transition, input.leader_commit.min(merged.acknowledged_index));
    push_append_response(transition, &input.from, AppendAck {
        is_success: true,
        request_prev_log_index: input.prev_log_index,
        match_index: merged.acknowledged_index,
    })?;
    debug_assert_eq!(transition.next.role, ReplicaRole::Follower);
    debug_assert!(transition.next.commit_index <= support::last_log_index(&transition.next));
    arm_election_timer(transition)
}

pub(super) fn handle_append_response(
    transition: &mut MessagePlan<'_>,
    input: AppendResponseInput,
) -> crate::denial::Result<()> {
    if input.term < transition.next.current_term || transition.next.role != ReplicaRole::Leader {
        return Ok(());
    }
    if input.follower_id != input.from {
        return Err(crate::denial::ReplicaError::Denied("Raft append response follower does not match its sender"));
    }
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    if transition.next.engine_profile.is_dynamic() {
        if input.config_epoch != transition.next.membership.config_epoch {
            return Ok(());
        }
        if transition.next.learners.contains_key(&input.follower_id)
            && !transition.next.membership.voters.contains(&input.follower_id)
        {
            return handle_learner_append_response(transition, input);
        }
        if !transition.next.membership.voters.contains(&input.follower_id) {
            return Ok(());
        }
    }
    debug_assert_eq!(transition.next.role, ReplicaRole::Leader);
    debug_assert_eq!(input.follower_id, input.from);
    if input.is_success {
        return apply_successful_response(transition, input);
    }
    apply_failed_response(transition, input)
}

fn handle_learner_append_response(
    transition: &mut MessagePlan<'_>,
    input: AppendResponseInput,
) -> crate::denial::Result<()> {
    let commit_index = transition.next.commit_index;
    if let Some(dynamic) = transition.next.dynamic_membership.as_mut() {
        if input.is_success {
            dynamic.learner_tracker_mut().record_append_ack(&input.follower_id, LearnerAck {
                match_index: input.match_index,
                leader_commit_index: commit_index,
            });
            if let Some(progress) = dynamic.learner_tracker().progress.get(&input.follower_id) {
                transition.next.next_index.insert(input.follower_id.clone(), progress.next_index);
            }
        } else {
            dynamic.learner_tracker_mut().record_append_conflict(&input.follower_id, input.conflict_index);
            if let Some(progress) = dynamic.learner_tracker().progress.get(&input.follower_id) {
                transition.next.next_index.insert(input.follower_id.clone(), progress.next_index);
            }
            transition.effects.push(support::append_effect_for(&transition.next, input.follower_id)?);
        }
    }
    elastic::mirror::sync_state_from_dynamic(&mut transition.next);
    debug_assert_eq!(transition.next.commit_index, commit_index);
    debug_assert!(transition.next.engine_profile.is_dynamic());
    Ok(())
}

fn become_follower(transition: &mut MessagePlan<'_>, leader_id: String) {
    transition.next.role = ReplicaRole::Follower;
    transition.next.leader_id = Some(leader_id);
    transition.next.votes_received.clear();
    transition.next.next_index.clear();
    transition.next.match_index.clear();
    transition.next.pending_reads.clear();
    transition.next.quorum_confirmed_term = None;
    transition.next.quorum_contact = None;
    election::poll::observe_leader_contact(&mut transition.next);
}

fn push_log_effects(transition: &mut MessagePlan<'_>, truncate_from: Option<u64>, appended: Vec<ReplicatedEntry>) {
    if truncate_from.is_none() && appended.is_empty() {
        return;
    }
    transition.effects.push(ReplicaEffect::PersistEntries {
        truncate_from,
        entries: appended,
    });
    transition.effects.push(ReplicaEffect::FlushLog {
        through_index: support::last_log_index(&transition.next),
    });
}

#[derive(Clone, Copy)]
struct AppendAck {
    is_success: bool,
    request_prev_log_index: u64,
    match_index: u64,
}

fn push_append_response(
    transition: &mut MessagePlan<'_>,
    recipient: &str,
    ack: AppendAck,
) -> crate::denial::Result<()> {
    let conflict_index = support::next_conflict_index(&transition.next)?;
    transition.effects.push(support::send_effect(
        &transition.next,
        recipient.to_owned(),
        support::append_response(&transition.next, support::AppendResponseFields {
            is_success: ack.is_success,
            request_prev_log_index: ack.request_prev_log_index,
            match_index: ack.match_index,
            conflict_index,
        }),
    ));
    Ok(())
}

fn arm_election_timer(transition: &mut MessagePlan<'_>) -> crate::denial::Result<()> {
    let timer_effect = support::arm_election_timer(&mut transition.next, transition.identity)?;
    transition.effects.push(timer_effect);
    Ok(())
}

fn apply_successful_response(
    transition: &mut MessagePlan<'_>,
    input: AppendResponseInput,
) -> crate::denial::Result<()> {
    if input.match_index < input.request_prev_log_index || input.match_index > support::last_log_index(&transition.next)
    {
        return Err(crate::denial::ReplicaError::Denied("Raft follower acknowledged an invalid log range"));
    }
    let prior_match = transition.next.match_index.get(&input.follower_id).copied().unwrap_or(0);
    if input.match_index < prior_match {
        return Ok(());
    }
    let next_index = input
        .match_index
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft follower next index overflow"))?;
    transition.next.match_index.insert(input.follower_id.clone(), input.match_index);
    transition.next.next_index.insert(input.follower_id, next_index);
    transition.next.quorum_confirmed_term = Some(transition.next.current_term);
    progress::advance_leader_commit(transition);
    Ok(())
}

fn apply_failed_response(transition: &mut MessagePlan<'_>, input: AppendResponseInput) -> crate::denial::Result<()> {
    let local_next = match transition.next.next_index.get(&input.from).copied() {
        Some(index) => index,
        None => support::next_conflict_index(&transition.next)?,
    };
    let response_next = input
        .request_prev_log_index
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft append response prefix overflow"))?;
    if response_next != local_next {
        return Ok(());
    }
    // r[impl molten.consensus.disk_loss_rebuild_entry]
    diskloss::notice::observe_failed_append(transition, &input.from, input.match_index);
    let decremented = local_next.checked_sub(NEXT_LOG_INDEX_STEP).unwrap_or(INITIAL_LOG_INDEX).max(INITIAL_LOG_INDEX);
    let retry_index = input.conflict_index.clamp(INITIAL_LOG_INDEX, decremented);
    transition.next.next_index.insert(input.from.clone(), retry_index);
    transition.effects.push(support::append_effect_for(&transition.next, input.from)?);
    Ok(())
}

fn apply_leader_commit(transition: &mut MessagePlan<'_>, leader_commit: u64) {
    let next_commit = leader_commit.min(support::last_log_index(&transition.next));
    if next_commit <= transition.next.commit_index {
        return;
    }
    let entries = support::entries_in_range(&transition.next, support::IndexRange {
        exclusive_start: transition.next.commit_index,
        inclusive_end: next_commit,
    });
    transition.next.commit_index = next_commit;
    transition.next.last_applied = next_commit;
    record_completed_requests(&mut transition.next, &entries);
    transition.effects.push(ReplicaEffect::PersistCommit {
        through_index: next_commit,
    });
    if !entries.is_empty() && transition.next.member_role.applies_state_machine() {
        transition.effects.push(ReplicaEffect::ApplyCommitted { entries });
    }
    elastic::mirror::on_commit_advanced(transition);
    debug_assert_eq!(transition.next.commit_index, next_commit);
    debug_assert_eq!(transition.next.last_applied, next_commit);
}
