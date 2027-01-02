//! Leader commit advancement and quorum-index calculation for replication responses.

use super::*;

/// Effects the executor adds around a guarded transition: the durable intent write and its clear
/// (the shell's `executor/batch.rs`).
const DURABLE_INTENT_FENCE_EFFECTS: usize = 2;
/// The commit record and the application batch that accompany every commit advancement.
const COMMIT_RECORD_EFFECTS: usize = 2;

/// Commit through the highest quorum-replicated current-term index, at most as many entries as the
/// step's effect budget leaves room for: each committed entry adds one proposal outcome, and the
/// executor fences the batch with a durable intent write and clear. Committing a prefix is safe
/// because every entry up to a quorum-replicated current-term index is committed; every later
/// successful append response continues from the new commit index.
// r[impl molten.consensus.raft_replication_and_recovery_liveness]
pub(super) fn advance_leader_commit(transition: &mut MessagePlan<'_>) {
    let quorum_commit = highest_quorum_index(&transition.next);
    if quorum_commit <= transition.next.commit_index {
        return;
    }
    let outcome_budget = transition
        .next
        .profile
        .max_effects_per_step
        .saturating_sub(transition.effects.len())
        .saturating_sub(DURABLE_INTENT_FENCE_EFFECTS)
        .saturating_sub(COMMIT_RECORD_EFFECTS);
    let Ok(outcome_budget) = u64::try_from(outcome_budget) else {
        return;
    };
    let next_commit = quorum_commit.min(transition.next.commit_index.saturating_add(outcome_budget));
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
    transition.effects.push(ReplicaEffect::ApplyCommitted {
        entries: entries.clone(),
    });
    // A leader no-op answers no client, so it has no proposal outcome.
    transition.effects.extend(entries.into_iter().filter(|entry| !entry.is_leader_noop()).map(|entry| {
        ReplicaEffect::ProposalOutcome {
            request_ref: entry.request_ref,
            disposition: ProposalDisposition::Committed,
            committed_index: Some(entry.index),
        }
    }));
    elastic::mirror::on_commit_advanced(transition);
    debug_assert_eq!(transition.next.commit_index, next_commit);
    debug_assert!(next_commit <= quorum_commit);
}

// r[impl molten.project.release_overflow_checks]
fn highest_quorum_index(state: &ReplicaState) -> u64 {
    let last = support::last_log_index(state);
    // At the largest representable commit index no higher candidate exists.
    let Some(first_candidate) = state.commit_index.checked_add(NEXT_LOG_INDEX_STEP) else {
        return state.commit_index;
    };
    debug_assert!(first_candidate > state.commit_index);
    debug_assert!(state.membership.quorum_count() > 0);
    for candidate in (first_candidate..=last).rev() {
        if support::term_at(state, candidate) != Some(state.current_term) {
            continue;
        }
        let replicated = state
            .membership
            .voters
            .iter()
            .filter(|voter| support::match_index_for(state, voter) >= candidate)
            .count();
        if replicated >= state.membership.quorum_count() {
            return candidate;
        }
    }
    state.commit_index
}

#[cfg(test)]
mod tests {
    // r[verify molten.project.release_overflow_checks]
    #[test]
    fn quorum_search_at_the_maximum_commit_index_returns_it_without_overflow() {
        let mut state = crate::tests::support::committed_leader();
        state.commit_index = u64::MAX;
        assert_eq!(super::highest_quorum_index(&state), u64::MAX);
    }
}
