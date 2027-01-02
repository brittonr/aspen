use crate::adapters::*;

struct FoldedGroupBatch {
    working_state: DurableState,
    last_transition: Option<DurableTransition>,
    prior_log_len: usize,
    ordered_mutations: usize,
    snapshot_ref: Option<String>,
}

/// Commit log appends, ordered key-value mutations, optional verified snapshot metadata, and
/// consensus hard state in **one single atomic Redb write transaction** (1 fsync total).
pub(super) fn commit_batch(
    adapter: &mut RedbDurableStateAdapter,
    batch: &GroupCommitBatch<'_>,
) -> molten_node_host::error::Result<GroupCommitReceipt> {
    adapter.admit(AdapterOperation::Mutation)?;
    let folded = fold_group_batch(adapter, batch)?;
    publish_batch_snapshot(adapter, batch)?;
    let new_records = folded.working_state.durable_log.get(folded.prior_log_len..).unwrap_or(&[]);
    let committed_log_records = new_records.len();
    let encoded_hard_state = match batch.hard_state {
        Some(hs) => Some(super::encode_hard_state(hs)?),
        None => None,
    };
    let attempt = write_group_batch(adapter, batch, &folded.working_state, new_records, encoded_hard_state.as_deref());
    let classification = classify_persistence(batch.durability, attempt.observation);
    adapter.health = health_after(adapter.health, classification);
    if let PersistenceClassification::Acknowledged(_) = classification {
        let envelope = match folded.last_transition {
            Some(transition) => Some(durable_transition(&adapter.profile, &transition)?),
            None => None,
        };
        adapter.state = folded.working_state;
        debug_assert!(adapter.state.durable_log.len() >= folded.prior_log_len);
        debug_assert_eq!(adapter.state.durable_log.len().saturating_sub(folded.prior_log_len), committed_log_records);
        return Ok(GroupCommitReceipt {
            committed_log_records,
            committed_ordered_mutations: folded.ordered_mutations,
            committed_snapshot_ref: folded.snapshot_ref,
            hard_state: batch.hard_state.cloned(),
            redb_transactions: 1,
            transition: envelope,
        });
    }
    if classification == PersistenceClassification::OutcomeUnknown {
        adapter.pending = Some(folded.working_state);
    }
    Err(attempt.error.unwrap_or_else(|| {
        molten_node_host::error::Failure::invalid_harness(format!("group-commit persistence was {classification:?}"))
    }))
}

fn fold_group_batch(
    adapter: &RedbDurableStateAdapter,
    batch: &GroupCommitBatch<'_>,
) -> molten_node_host::error::Result<FoldedGroupBatch> {
    if let Some((snapshot_req, bytes)) = batch.snapshot {
        let actual_ref = blake3_ref(bytes);
        if actual_ref != snapshot_req.content_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "snapshot content ref mismatch: expected={} actual={actual_ref}",
                snapshot_req.content_ref
            )));
        }
    }
    let mut working_state = adapter.state.clone();
    let mut last_transition: Option<DurableTransition> = None;
    let prior_log_len = working_state.durable_log.len();
    for append in batch.appends {
        let transition = append_log(&adapter.profile.profile, &working_state, append)
            .map_err(|issues| adapter_validation_error("group-commit append", &issues))?;
        working_state = transition.next.clone();
        last_transition = Some(transition);
    }
    let ordered_mutations = if let Some(ordered_req) = batch.ordered_batch {
        let transition = apply_atomic_batch(&adapter.profile.profile, &working_state, ordered_req)
            .map_err(|issues| adapter_validation_error("group-commit ordered batch", &issues))?;
        working_state = transition.next.clone();
        last_transition = Some(transition);
        ordered_req.mutations.len()
    } else {
        0
    };
    let snapshot_ref = if let Some((snapshot_req, _bytes)) = batch.snapshot {
        let transition = create_snapshot(&adapter.profile.profile, &working_state, snapshot_req)
            .map_err(|issues| adapter_validation_error("group-commit snapshot", &issues))?;
        working_state = transition.next.clone();
        last_transition = Some(transition);
        Some(snapshot_req.snapshot_ref.clone())
    } else {
        None
    };
    debug_assert!(working_state.durable_log.len() >= prior_log_len);
    debug_assert_eq!(snapshot_ref.is_some(), batch.snapshot.is_some());
    Ok(FoldedGroupBatch {
        working_state,
        last_transition,
        prior_log_len,
        ordered_mutations,
        snapshot_ref,
    })
}

fn publish_batch_snapshot(
    adapter: &mut RedbDurableStateAdapter,
    batch: &GroupCommitBatch<'_>,
) -> molten_node_host::error::Result<()> {
    let Some((snapshot_req, bytes)) = batch.snapshot else {
        return Ok(());
    };
    let (observation, failure) =
        publish_snapshot_payload(&adapter.root, &adapter.publication, &snapshot_req.content_ref, bytes)?;
    let decision = snapshot_metadata_decision(observation);
    debug_assert!(!snapshot_req.content_ref.is_empty());
    debug_assert_eq!(
        matches!(decision, SnapshotMetadataDecision::Abandon),
        observation == SnapshotPublicationObservation::NotCommitted
    );
    match decision {
        SnapshotMetadataDecision::CommitMetadata => Ok(()),
        SnapshotMetadataDecision::VerifyExistingThenCommit => {
            if !snapshot_payload_matches(&adapter.root, &snapshot_req.content_ref) {
                adapter.health = health_after(adapter.health, PersistenceClassification::CorruptOrInconsistent);
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "existing snapshot payload does not match its content identity",
                ));
            }
            Ok(())
        }
        SnapshotMetadataDecision::Abandon => Err(molten_node_host::error::Failure::invalid_harness(format!(
            "snapshot payload publication did not commit: {}",
            failure.unwrap_or_default()
        ))),
        SnapshotMetadataDecision::QuarantineUntilReconciled => {
            adapter.health = health_after(adapter.health, PersistenceClassification::OutcomeUnknown);
            Err(molten_node_host::error::Failure::invalid_harness(
                "snapshot payload committed with unknown durability; metadata withheld until reconciliation",
            ))
        }
    }
}

fn write_group_batch(
    adapter: &RedbDurableStateAdapter,
    batch: &GroupCommitBatch<'_>,
    working_state: &DurableState,
    new_records: &[LogRecord],
    encoded_hard_state: Option<&[u8]>,
) -> PersistenceAttempt {
    write_observed(&adapter.database, |write| {
        let mut hs_table = write.open_table(HARD_STATE_TABLE).map_err(adapter_error)?;
        if let Some(next_hs) = batch.hard_state {
            let existing = match hs_table.get(HARD_STATE_KEY).map_err(adapter_error)? {
                Some(guard) => Some(super::decode_hard_state(guard.value())?),
                None => None,
            };
            super::validate_hard_state_monotonicity(existing.as_ref(), next_hs)?;
        }
        if !new_records.is_empty() {
            let mut log_table = write.open_table(LOG_TABLE).map_err(adapter_error)?;
            for record in new_records {
                let encoded = encode_log_record(record)?;
                log_table.insert(record.sequence, encoded.as_slice()).map_err(adapter_error)?;
            }
        }
        if let Some(ordered_req) = batch.ordered_batch {
            let mut ordered_table = write.open_table(ORDERED_TABLE).map_err(adapter_error)?;
            for mutation in &ordered_req.mutations {
                match mutation {
                    OrderedMutation::Put { key, .. } => {
                        let value = working_state.ordered.get(key).ok_or_else(|| {
                            molten_node_host::error::Failure::invalid_harness(
                                "admitted ordered mutation produced no value",
                            )
                        })?;
                        let encoded = encode_versioned_value(value)?;
                        ordered_table.insert(key.as_slice(), encoded.as_slice()).map_err(adapter_error)?;
                    }
                    OrderedMutation::Delete { key, .. } => {
                        ordered_table.remove(key.as_slice()).map_err(adapter_error)?;
                    }
                }
            }
        }
        if let Some((snapshot_req, _bytes)) = batch.snapshot {
            let snapshot = working_state.snapshots.get(&snapshot_req.snapshot_ref).ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("admitted snapshot transition produced no snapshot")
            })?;
            let encoded = encode_snapshot(snapshot)?;
            let mut snap_table = write.open_table(SNAPSHOT_TABLE).map_err(adapter_error)?;
            snap_table.insert(snapshot_req.snapshot_ref.as_str(), encoded.as_slice()).map_err(adapter_error)?;
        }
        if let (Some(next_hs), Some(encoded_hs)) = (batch.hard_state, encoded_hard_state) {
            let max_log_seq = working_state.durable_log.last().map_or(0, |r| r.sequence);
            let max_snap_seq =
                working_state.snapshots.values().filter_map(|s| s.covered_log_sequence).max().unwrap_or(0);
            let max_durable_seq = max_log_seq.max(max_snap_seq);
            if next_hs.commit_index > max_durable_seq {
                return Err(molten_node_host::error::Failure::invalid_harness(format!(
                    "W7 invariant violation: commit_index {} exceeds durable log/snapshot sequence {}",
                    next_hs.commit_index, max_durable_seq
                )));
            }
            hs_table.insert(HARD_STATE_KEY, encoded_hs).map_err(adapter_error)?;
        }
        Ok(())
    })
}
