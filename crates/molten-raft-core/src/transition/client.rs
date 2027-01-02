use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) struct ProposalInput {
    pub(super) request_ref: String,
    pub(super) command_ref: String,
    pub(super) command_schema_ref: String,
}

pub(super) fn handle_proposal(state: &ReplicaState, input: ProposalInput) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    validation::validate_content_ref(&input.request_ref, crate::denial::refs::FieldLabel("Raft proposal request ref"))?;
    validation::validate_content_ref(&input.command_ref, crate::denial::refs::FieldLabel("Raft proposal command ref"))?;
    validation::validate_content_ref(
        &input.command_schema_ref,
        crate::denial::refs::FieldLabel("Raft proposal command schema ref"),
    )?;
    if !matches!(state.rejoin, ReplicaRejoin::Voter) {
        return proposal_outcome(state, input.request_ref, ProposalDisposition::Denied, None);
    }
    // The reserved no-op refs belong to the leader's election entry; a client may not forge one.
    if uses_reserved_noop_ref(ProposalRefs {
        request_ref: &input.request_ref,
        command_ref: &input.command_ref,
        command_schema_ref: &input.command_schema_ref,
    }) {
        return proposal_outcome(state, input.request_ref, ProposalDisposition::Denied, None);
    }
    // r[impl molten.consensus.bounded_request_dedup]
    // Committed duplicates are recognized only through the deterministic request window; an older
    // committed entry still present in the local log does not count, so the decision never depends on
    // when this replica last snapshotted.
    if let Some(committed_index) = state.completed_requests.get(&input.request_ref).copied() {
        return proposal_outcome(state, input.request_ref, ProposalDisposition::Committed, Some(committed_index));
    }
    if state.log.iter().any(|e| e.index > state.commit_index && e.request_ref == input.request_ref) {
        return proposal_outcome(state, input.request_ref, ProposalDisposition::Retryable, None);
    }
    if state.role != ReplicaRole::Leader {
        return proposal_outcome(state, input.request_ref, ProposalDisposition::Retryable, None);
    }
    // A cut-off leader still appends: the consensus fast path assigns a command its log position
    // before proposing it, so a refused proposal would hand that position to a later command. The
    // reliability host refuses writes at a cut-off leader before proposing instead.
    if state.log.len() >= state.profile.max_log_entries {
        return proposal_outcome(state, input.request_ref, ProposalDisposition::Denied, None);
    }
    debug_assert_eq!(state.role, ReplicaRole::Leader);
    debug_assert!(state.log.len() < state.profile.max_log_entries);
    append_proposal(state, input)
}

pub(super) fn handle_read(
    state: &ReplicaState,
    request_ref: String,
    mode: ReadMode,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    validation::validate_content_ref(&request_ref, crate::denial::refs::FieldLabel("Raft read request ref"))?;
    if !matches!(state.rejoin, ReplicaRejoin::Voter) {
        return read_outcome(state, request_ref, mode, ReadDisposition::Denied);
    }
    debug_assert_eq!(state.lifecycle, ReplicaLifecycle::Running);
    debug_assert!(!request_ref.is_empty());
    match mode {
        ReadMode::LocalStale => read_outcome(state, request_ref, mode, ReadDisposition::Local),
        ReadMode::Lease => read_outcome(state, request_ref, mode, ReadDisposition::Retryable),
        ReadMode::Linearizable if state.role != ReplicaRole::Leader => {
            read_outcome(state, request_ref, mode, ReadDisposition::Retryable)
        }
        // r[impl molten.consensus.raft_leader_quorum_contact]
        // Without quorum contact the read's probes would go unanswered: it is refused before it is
        // recorded, so reads attempted during the outage never fill the pending-read bound.
        ReadMode::Linearizable if election::quorum::is_cut_off_leader(state) => {
            read_outcome(state, request_ref, mode, ReadDisposition::Retryable)
        }
        ReadMode::Linearizable if state.pending_reads.contains_key(&request_ref) => {
            read_outcome(state, request_ref, mode, ReadDisposition::Retryable)
        }
        ReadMode::Linearizable if state.pending_reads.len() >= MAX_PENDING_REPLICA_READS => {
            read_outcome(state, request_ref, mode, ReadDisposition::Retryable)
        }
        // r[impl molten.consensus.linearizable_reads]
        // An earlier leader may have committed and acknowledged an index above this leader's commit
        // index, so a read index taken now could miss that write.
        ReadMode::Linearizable if !support::is_commit_index_current(state) => {
            read_outcome(state, request_ref, mode, ReadDisposition::Retryable)
        }
        ReadMode::Linearizable => begin_linearizable_read(state, request_ref),
    }
}

fn read_outcome(
    state: &ReplicaState,
    request_ref: String,
    mode: ReadMode,
    disposition: ReadDisposition,
) -> crate::denial::Result<ReplicaTransition> {
    finish(state.clone(), vec![ReplicaEffect::ReadOutcome {
        request_ref,
        mode,
        disposition,
        observed_index: state.last_applied,
    }])
}

fn begin_linearizable_read(state: &ReplicaState, request_ref: String) -> crate::denial::Result<ReplicaTransition> {
    if state.engine_profile.is_dynamic() && !state.membership.voters.contains(&state.node_id) {
        return read_outcome(state, request_ref, ReadMode::Linearizable, ReadDisposition::Retryable);
    }
    let mut next = state.clone();
    let pending = PendingReplicaRead {
        request_ref: request_ref.clone(),
        term: state.current_term,
        required_index: state.commit_index,
        acknowledgements: alloc::collections::BTreeSet::from([state.node_id.clone()]),
    };
    if let Some(dynamic) = next.dynamic_membership.as_mut() {
        let _ = dynamic.rounds_mut().open_round(
            crate::reconfig::QuorumRoundKind::ReadProbe,
            request_ref.clone(),
            state.current_term,
            [state.node_id.clone()],
        );
    }
    let effects = support::peers(&next).into_iter().map(|peer| read_probe(&next, peer, &pending)).collect();
    next.pending_reads.insert(request_ref, pending);
    debug_assert_eq!(next.role, ReplicaRole::Leader);
    debug_assert!(next.pending_reads.len() <= MAX_PENDING_REPLICA_READS);
    finish(next, effects)
}

/// The leader's `ReadProbe` for `pending` to `peer`.
fn read_probe(state: &ReplicaState, peer: String, pending: &PendingReplicaRead) -> ReplicaEffect {
    support::send_effect(state, peer, Message::ReadProbe {
        term: state.current_term,
        leader_id: state.node_id.clone(),
        request_ref: pending.request_ref.clone(),
        required_index: pending.required_index,
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    })
}

/// The `ReadProbe`s of every current-term pending read again, to each peer that has not
/// acknowledged it, at most `budget` of them.
///
/// A read's first probes go out once, when it starts. Without a repeat, a probe or acknowledgement
/// lost to a partition holds the read pending until the term ends, and while it is pending its
/// request ref is refused as retryable (and 128 such reads refuse every read). Each leader
/// heartbeat repeats them, so the read completes once a quorum is reachable again. Reads go in
/// request-ref order and peers in membership order, so a budget too small for all of them repeats
/// the same prefix until those reads complete.
// r[impl molten.consensus.raft_pending_read_reprobe]
pub(super) fn reprobe_pending_reads(state: &ReplicaState, budget: usize) -> Vec<ReplicaEffect> {
    let peers = support::peers(state);
    state
        .pending_reads
        .values()
        .filter(|pending| pending.term == state.current_term)
        .flat_map(|pending| {
            peers
                .iter()
                .filter(|peer| !pending.acknowledgements.contains(*peer))
                .map(move |peer| read_probe(state, peer.clone(), pending))
        })
        .take(budget)
        .collect()
}

pub(super) fn handle_create_snapshot(
    state: &ReplicaState,
    application_state_ref: String,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    validation::validate_content_ref(
        &application_state_ref,
        crate::denial::refs::FieldLabel("Raft snapshot application state ref"),
    )?;
    if !matches!(state.rejoin, ReplicaRejoin::Voter) {
        return Err(crate::denial::ReplicaError::Denied("unreconciled Raft participant cannot publish snapshots"));
    }
    if state.last_applied == INITIAL_COMMIT_INDEX {
        return Err(crate::denial::ReplicaError::Denied("Raft snapshot requires a committed application boundary"));
    }
    if state.snapshot.as_ref().is_some_and(|snapshot| snapshot.last_included_index >= state.last_applied) {
        return Err(crate::denial::ReplicaError::Denied("Raft snapshot boundary has not advanced"));
    }
    let last_included_term = support::term_at(state, state.last_applied)
        .ok_or(crate::denial::ReplicaError::Denied("Raft snapshot boundary term is absent"))?;
    let mut next = state.clone();
    let (membership_ref, config_epoch) = if next.engine_profile.is_dynamic() {
        let dynamic = next
            .dynamic_membership
            .as_mut()
            .ok_or(crate::denial::ReplicaError::Denied("dynamic Raft replica lacks dynamic membership state"))?;
        let boundary = dynamic
            .compact_snapshot(LogPosition {
                index: next.last_applied,
                term: last_included_term,
            })
            .map_err(elastic::reconfig_to_replica_error)?;
        (boundary.config.config_ref, boundary.config.config_epoch)
    } else {
        (state.membership.membership_ref.clone(), state.membership.config_epoch)
    };
    let mut snapshot = ReplicaSnapshot {
        snapshot_ref: String::new(),
        group_binding_ref: state.profile.group_binding_ref.clone(),
        membership_ref,
        config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
        last_included_index: state.last_applied,
        last_included_term,
        application_state_ref,
        completed_requests: state.completed_requests.clone(),
    };
    snapshot.snapshot_ref = support::snapshot_ref(&snapshot, identity)?;
    next.log.retain(|entry| entry.index > snapshot.last_included_index);
    next.snapshot = Some(snapshot.clone());
    debug_assert!(!snapshot.snapshot_ref.is_empty());
    debug_assert_eq!(snapshot.last_included_index, state.last_applied);
    finish(next, vec![ReplicaEffect::PersistSnapshot {
        snapshot,
        is_suffix_retained: true,
    }])
}

pub(super) fn handle_begin_drain(state: &ReplicaState) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    let mut next = state.clone();
    next.lifecycle = ReplicaLifecycle::Draining;
    next.pending_reads.clear();
    finish(next, vec![ReplicaEffect::LifecycleChanged {
        lifecycle: ReplicaLifecycle::Draining,
    }])
}

pub(super) fn handle_stop(state: &ReplicaState) -> crate::denial::Result<ReplicaTransition> {
    if state.lifecycle == ReplicaLifecycle::Stopped {
        return finish(state.clone(), Vec::new());
    }
    let mut next = state.clone();
    next.lifecycle = ReplicaLifecycle::Stopped;
    next.role = ReplicaRole::Follower;
    next.leader_id = None;
    next.pending_reads.clear();
    next.quorum_confirmed_term = None;
    next.quorum_contact = None;
    next.is_leader_contact_fresh = false;
    next.pre_vote = None;
    finish(next, vec![ReplicaEffect::LifecycleChanged {
        lifecycle: ReplicaLifecycle::Stopped,
    }])
}

fn proposal_outcome(
    state: &ReplicaState,
    request_ref: String,
    disposition: ProposalDisposition,
    committed_index: Option<u64>,
) -> crate::denial::Result<ReplicaTransition> {
    finish(state.clone(), vec![ReplicaEffect::ProposalOutcome {
        request_ref,
        disposition,
        committed_index,
    }])
}

fn append_proposal(state: &ReplicaState, input: ProposalInput) -> crate::denial::Result<ReplicaTransition> {
    let mut next = state.clone();
    let index = support::last_log_index(&next)
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft proposal log index overflow"))?;
    let entry = ReplicatedEntry {
        index,
        term: next.current_term,
        request_ref: input.request_ref,
        command_ref: input.command_ref,
        command_schema_ref: input.command_schema_ref,
    };
    next.log.push(entry.clone());
    next.match_index.insert(next.node_id.clone(), index);
    let mut effects = vec![
        ReplicaEffect::PersistEntries {
            truncate_from: None,
            entries: vec![entry],
        },
        ReplicaEffect::FlushLog { through_index: index },
    ];
    effects.extend(support::append_effects_for_all(&next)?);
    debug_assert_eq!(next.log.last().map(|item| item.index), Some(index));
    debug_assert!(effects.len() >= 2);
    finish(next, effects)
}
