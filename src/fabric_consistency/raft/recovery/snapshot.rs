use super::*;

pub(super) fn replay_snapshot(
    state: &mut ReplicaState,
    durable_commit_index: &mut u64,
    snapshot: Option<ReplicaSnapshot>,
) -> crate::failures::Result<()> {
    if let Some(snapshot) = &snapshot {
        *durable_commit_index = (*durable_commit_index).max(snapshot.last_included_index);
    }
    install_snapshot(state, *durable_commit_index, snapshot)
}

pub(super) fn install_snapshot(
    state: &mut ReplicaState,
    durable_commit_index: u64,
    snapshot: Option<ReplicaSnapshot>,
) -> crate::failures::Result<()> {
    let Some(snapshot) = snapshot else {
        return Ok(());
    };
    let is_group_bound = snapshot.group_binding_ref == state.profile.group_binding_ref
        && snapshot.membership_ref == state.membership.membership_ref;
    let is_epoch_bound =
        snapshot.config_epoch == state.membership.config_epoch && snapshot.fencing_epoch == state.profile.fencing_epoch;
    if !is_group_bound || !is_epoch_bound || snapshot.last_included_index > durable_commit_index {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft recovered snapshot binding or boundary mismatch",
        ));
    }
    for index in snapshot.completed_requests.values() {
        if *index == INITIAL_COMMIT_INDEX || *index > snapshot.last_included_index {
            return Err(crate::failures::Failure::invalid_harness(
                "recovered snapshot completed request index is out of range",
            ));
        }
    }
    state.completed_requests.clone_from(&snapshot.completed_requests);
    let has_matching_boundary = state
        .log
        .iter()
        .any(|entry| entry.index == snapshot.last_included_index && entry.term == snapshot.last_included_term);
    state.log.retain(|entry| has_matching_boundary && entry.index > snapshot.last_included_index);
    state.snapshot = Some(snapshot);
    debug_assert!(state.snapshot.is_some());
    debug_assert!(durable_commit_index >= state.snapshot.as_ref().map_or(0, |s| s.last_included_index));
    Ok(())
}

pub(super) fn support_last_log_index(state: &ReplicaState) -> u64 {
    state.log.last().map_or_else(
        || state.snapshot.as_ref().map_or(INITIAL_COMMIT_INDEX, |snapshot| snapshot.last_included_index),
        |entry| entry.index,
    )
}

pub(super) fn r#ref(
    state: &ReplicaState,
    durable_record_refs: &[String],
    snapshot_bytes: Option<&[u8]>,
) -> crate::failures::Result<String> {
    let snapshot_content_ref = snapshot_bytes.map(crate::codec::content_ref_from_bytes);
    let snapshot_value = snapshot_content_ref.as_deref().map_or_else(
        || crate::codec::record("none", Vec::new()),
        |reference| crate::codec::record("some", vec![crate::codec::string(reference)]),
    );
    crate::codec::canonical_hash(&crate::codec::record("raft-recovery-plan-v2", vec![
        crate::codec::string(&state.profile.group_binding_ref),
        crate::codec::string(&state.node_id),
        crate::codec::u64_value(state.profile.service_generation),
        crate::codec::u64_value(state.current_term),
        crate::codec::u64_value(state.commit_index),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(matches!(state.rejoin, ReplicaRejoin::Recovering(_)))),
        crate::codec::sequence(durable_record_refs.iter().map(crate::codec::string).collect()),
        snapshot_value,
    ]))
}

pub(super) fn finish_recovered_state(
    state: &mut ReplicaState,
    durable_commit_index: u64,
) -> crate::failures::Result<()> {
    state.last_applied = durable_commit_index;
    let log_term = state
        .log
        .iter()
        .map(|entry| entry.term)
        .chain(state.snapshot.iter().map(|snapshot| snapshot.last_included_term))
        .max()
        .unwrap_or(INITIAL_TERM);
    let is_hard_state_lost = state.current_term < log_term;
    let is_recovery_required = is_hard_state_lost || matches!(state.rejoin, ReplicaRejoin::Recovering(_));
    if is_hard_state_lost {
        state.current_term = log_term;
        state.voted_for = Some(state.node_id.clone());
    }
    state.election_timer_sequence = INITIAL_ELECTION_TIMER_SEQUENCE;
    state.active_election_timer_ref = election_timer_ref(&molten_raft_core::identity::ElectionTimer {
        group_binding_ref: &state.profile.group_binding_ref,
        node_id: &state.node_id,
        service_generation: state.profile.service_generation,
        term: state.current_term,
        sequence: state.election_timer_sequence,
    })?;
    // A rebuild re-derives the floor and catches up from a leader, so it outranks local suspicion.
    if is_recovery_required && !matches!(state.rejoin, ReplicaRejoin::Rebuilding(_)) {
        state.rejoin = ReplicaRejoin::Recovering(RecoveryRound {
            round_ref: state.active_election_timer_ref.clone(),
            fence_term: None,
            peers: std::collections::BTreeMap::new(),
        });
    }
    debug_assert_eq!(state.last_applied, durable_commit_index);
    debug_assert!(!state.active_election_timer_ref.is_empty());
    validate_recovered_replica_state(state)
}

pub(super) fn initial_effects(
    state: &ReplicaState,
    replay_entries: &[ReplicatedEntry],
) -> crate::failures::Result<Vec<ReplicaEffect>> {
    let mut effects = Vec::with_capacity(state.profile.max_effects_per_step);
    if matches!(state.rejoin, ReplicaRejoin::Recovering(_)) {
        effects.push(ReplicaEffect::PersistHardState {
            term: state.current_term,
            voted_for: state.voted_for.clone(),
            is_recovery_required: true,
        });
    }
    if let Some(snapshot) = &state.snapshot {
        effects.push(ReplicaEffect::RestoreApplicationSnapshot {
            snapshot: snapshot.clone(),
        });
    }
    if !replay_entries.is_empty() {
        effects.push(ReplicaEffect::ApplyCommitted {
            entries: replay_entries.to_vec(),
        });
    }
    effects.push(ReplicaEffect::ArmElectionTimer {
        timer_ref: state.active_election_timer_ref.clone(),
    });
    if effects.len() > state.profile.max_effects_per_step {
        return Err(crate::failures::Failure::invalid_harness("live Raft recovery exceeds the admitted effect bound"));
    }
    debug_assert!(!effects.is_empty());
    debug_assert!(effects.len() <= state.profile.max_effects_per_step);
    Ok(effects)
}

pub(super) fn validate_record_sequence(
    record: &crate::fabric_durability::LogRecord,
    expected_sequence: &mut u64,
) -> crate::failures::Result<()> {
    if record.sequence != *expected_sequence {
        return Err(crate::failures::Failure::invalid_harness("live Raft recovery durable sequence has a gap"));
    }
    *expected_sequence = expected_sequence
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft recovery durable sequence overflow"))?;
    if crate::codec::content_ref_from_bytes(&record.value) != record.value_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft recovery durable record content ref mismatch",
        ));
    }
    Ok(())
}

pub(super) fn apply_durable_record(
    state: &mut ReplicaState,
    durable_commit_index: &mut u64,
    input: CompactionRecordInput<'_>,
    base_replay: &mut CompactionReplay,
    boundary: (&mut Option<u64>, &mut Option<bool>),
) -> crate::failures::Result<()> {
    let (boundary_term, is_suffix_retained) = boundary;
    let is_covered = input.is_covered;
    let value = input.value;
    if replay_base_record(state, durable_commit_index, input, base_replay, boundary_term)? {
        // Framed mutations never affect the reconstructed suffix before their footer.
    } else if is_covered {
        replay_snapshot_prefix(state, durable_commit_index, value, boundary_term, is_suffix_retained)?;
    } else {
        replay_value(state, durable_commit_index, value)?;
    }
    Ok(())
}

pub(super) fn enforce_snapshot_coverage(
    state: &mut ReplicaState,
    snapshot_boundary: Option<(u64, u64)>,
    durable_commit_index: u64,
    boundary_term: Option<u64>,
    is_suffix_retained: Option<bool>,
) -> crate::failures::Result<()> {
    if snapshot_boundary.is_some_and(|(_, term)| !is_suffix_retained.unwrap_or(Some(term) == boundary_term)) {
        if snapshot_boundary.is_some_and(|(index, _)| durable_commit_index > index) {
            return Err(crate::failures::Failure::invalid_harness("snapshot conflicts with a committed suffix"));
        }
        state.log.clear();
    }
    Ok(())
}

pub(super) fn finish_compaction_base(
    state: &mut ReplicaState,
    durable_commit_index: &mut u64,
    header_ref_field: &preserves::Value<preserves::IOValue>,
    progress: &mut CompactionReplay,
    boundary_term: &mut Option<u64>,
) -> crate::failures::Result<()> {
    let base = progress
        .pending
        .take()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("compaction footer without a base"))?;
    if canonical::required_string(header_ref_field, "compaction header ref")? != base.value_ref
        || base.entries.len() != base.entry_count
    {
        return Err(crate::failures::Failure::invalid_harness("incomplete or mismatched compaction base"));
    }
    let snapshot_boundary = state
        .snapshot
        .as_ref()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("compaction footer requires its snapshot"))?
        .last_included_index;
    let mut entries = base.entries;
    if let Some(entry) = entries.iter().find(|entry| entry.index == snapshot_boundary) {
        *boundary_term = Some(entry.term);
    }
    entries.retain(|entry| entry.index > snapshot_boundary);
    // A base may not replace or omit any already reconstructed committed entry.
    if state.log.iter().filter(|entry| entry.index <= *durable_commit_index).any(|entry| {
        entry
            .index
            .checked_sub(snapshot_boundary)
            .and_then(|offset| offset.checked_sub(1))
            .and_then(|offset| usize::try_from(offset).ok())
            .and_then(|offset| entries.get(offset))
            != Some(entry)
    }) {
        return Err(crate::failures::Failure::invalid_harness("compaction base changes committed entries"));
    }
    state.log.clear();
    apply_log_mutation(state, *durable_commit_index, None, entries)?;
    *durable_commit_index = (*durable_commit_index).max(base.commit_index);
    if *durable_commit_index > support_last_log_index(state) {
        return Err(crate::failures::Failure::invalid_harness("compaction base omits committed suffix"));
    }
    if base.boundary == snapshot_boundary {
        *boundary_term = state.snapshot.as_ref().map(|snapshot| snapshot.last_included_term);
    }
    progress.is_required_complete = true;
    debug_assert!(progress.pending.is_none());
    debug_assert!(*durable_commit_index >= base.commit_index);
    Ok(())
}
