use super::decode_hard_state;
use super::encode_hard_state;
use super::validate_hard_state_monotonicity;
use crate::adapters::*;

impl RedbDurableStateAdapter {
    /// Commit log appends, ordered key-value mutations, optional verified snapshot metadata, and
    /// consensus hard state in **one single atomic Redb write transaction** (1 fsync total).
    pub fn commit_batch(
        &mut self,
        batch: &GroupCommitBatch<'_>,
    ) -> molten_node_host::error::Result<GroupCommitReceipt> {
        self.admit(AdapterOperation::Mutation)?;

        if let Some((snapshot_req, bytes)) = batch.snapshot {
            let actual_ref = blake3_ref(bytes);
            if actual_ref != snapshot_req.content_ref {
                return Err(molten_node_host::error::Failure::invalid_harness(format!(
                    "snapshot content ref mismatch: expected={} actual={actual_ref}",
                    snapshot_req.content_ref
                )));
            }
        }

        // Purely fold all requested durable transitions before touching disk.
        let mut working_state = self.state.clone();
        let mut last_transition: Option<DurableTransition> = None;
        let prior_log_len = working_state.durable_log.len();

        for append in batch.appends {
            let transition = append_log(&self.profile.profile, &working_state, append)
                .map_err(|issues| adapter_validation_error("group-commit append", &issues))?;
            working_state = transition.next.clone();
            last_transition = Some(transition);
        }

        let ordered_mutations = if let Some(ordered_req) = batch.ordered_batch {
            let transition = apply_atomic_batch(&self.profile.profile, &working_state, ordered_req)
                .map_err(|issues| adapter_validation_error("group-commit ordered batch", &issues))?;
            working_state = transition.next.clone();
            last_transition = Some(transition);
            ordered_req.mutations.len()
        } else {
            0
        };

        let snapshot_ref = if let Some((snapshot_req, _bytes)) = batch.snapshot {
            let transition = create_snapshot(&self.profile.profile, &working_state, snapshot_req)
                .map_err(|issues| adapter_validation_error("group-commit snapshot", &issues))?;
            working_state = transition.next.clone();
            last_transition = Some(transition);
            Some(snapshot_req.snapshot_ref.clone())
        } else {
            None
        };

        // W7 crash-safe ordering: publish and parent-sync snapshot payload BEFORE opening the Redb txn.
        if let Some((snapshot_req, bytes)) = batch.snapshot {
            let (observation, failure) =
                publish_snapshot_payload(&self.root, &self.publication, &snapshot_req.content_ref, bytes)?;
            match snapshot_metadata_decision(observation) {
                SnapshotMetadataDecision::CommitMetadata => {}
                SnapshotMetadataDecision::VerifyExistingThenCommit => {
                    if !snapshot_payload_matches(&self.root, &snapshot_req.content_ref) {
                        self.health = health_after(self.health, PersistenceClassification::CorruptOrInconsistent);
                        return Err(molten_node_host::error::Failure::invalid_harness(
                            "existing snapshot payload does not match its content identity",
                        ));
                    }
                }
                SnapshotMetadataDecision::Abandon => {
                    return Err(molten_node_host::error::Failure::invalid_harness(format!(
                        "snapshot payload publication did not commit: {}",
                        failure.unwrap_or_default()
                    )));
                }
                SnapshotMetadataDecision::QuarantineUntilReconciled => {
                    self.health = health_after(self.health, PersistenceClassification::OutcomeUnknown);
                    return Err(molten_node_host::error::Failure::invalid_harness(
                        "snapshot payload committed with unknown durability; metadata withheld until reconciliation",
                    ));
                }
            }
        }

        let new_records = working_state.durable_log.get(prior_log_len..).unwrap_or(&[]);
        let committed_log_records = new_records.len();

        let encoded_hard_state = match batch.hard_state {
            Some(hs) => Some(encode_hard_state(hs)?),
            None => None,
        };

        // Single atomic Redb write transaction (1 fsync total).
        let attempt = write_observed(&self.database, |write| {
            let mut hs_table = write.open_table(HARD_STATE_TABLE).map_err(adapter_error)?;
            if let Some(next_hs) = batch.hard_state {
                let existing = match hs_table.get(HARD_STATE_KEY).map_err(adapter_error)? {
                    Some(guard) => Some(decode_hard_state(guard.value())?),
                    None => None,
                };
                validate_hard_state_monotonicity(existing.as_ref(), next_hs)?;
            }

            // 1. Log appends
            if !new_records.is_empty() {
                let mut log_table = write.open_table(LOG_TABLE).map_err(adapter_error)?;
                for record in new_records {
                    let encoded = encode_log_record(record)?;
                    log_table.insert(record.sequence, encoded.as_slice()).map_err(adapter_error)?;
                }
            }

            // 2. Ordered store batch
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

            // 3. Snapshot metadata (payload is already synchronized on disk above)
            if let Some((snapshot_req, _bytes)) = batch.snapshot {
                let snapshot = working_state.snapshots.get(&snapshot_req.snapshot_ref).ok_or_else(|| {
                    molten_node_host::error::Failure::invalid_harness(
                        "admitted snapshot transition produced no snapshot",
                    )
                })?;
                let encoded = encode_snapshot(snapshot)?;
                let mut snap_table = write.open_table(SNAPSHOT_TABLE).map_err(adapter_error)?;
                snap_table.insert(snapshot_req.snapshot_ref.as_str(), encoded.as_slice()).map_err(adapter_error)?;
            }

            // 4. Hard-state + W7 commit_index boundary verification
            if let (Some(next_hs), Some(encoded_hs)) = (batch.hard_state, &encoded_hard_state) {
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
                hs_table.insert(HARD_STATE_KEY, encoded_hs.as_slice()).map_err(adapter_error)?;
            }

            Ok(())
        });

        let classification = classify_persistence(batch.durability, attempt.observation);
        self.health = health_after(self.health, classification);
        if let PersistenceClassification::Acknowledged(_) = classification {
            let envelope = match last_transition {
                Some(transition) => Some(durable_transition(&self.profile, &transition)?),
                None => None,
            };
            self.state = working_state;
            return Ok(GroupCommitReceipt {
                committed_log_records,
                committed_ordered_mutations: ordered_mutations,
                committed_snapshot_ref: snapshot_ref,
                hard_state: batch.hard_state.cloned(),
                redb_transactions: 1,
                transition: envelope,
            });
        }
        if classification == PersistenceClassification::OutcomeUnknown {
            self.pending = Some(working_state);
        }
        Err(attempt.error.unwrap_or_else(|| {
            molten_node_host::error::Failure::invalid_harness(format!(
                "group-commit persistence was {classification:?}"
            ))
        }))
    }
}
