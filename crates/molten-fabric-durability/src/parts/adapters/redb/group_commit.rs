//! Atomic single-transaction Redb group-commit batching for [`RedbDurableStateAdapter`].
//!
//! Commits hard-state (`current_term`, `voted_for`, `commit_index`, `fencing_token`), appended
//! durable log records, optional ordered key-value mutations, and optional verified snapshot
//! metadata in ONE single Redb write transaction (1 fsync), preserving W7 crash-safe ordering
//! (snapshot payload synchronized to disk before metadata/hard-state commit) and rejecting
//! non-monotonic term/fencing-token regressions fail-closed.

use super::*;

/// Persisted Raft-compatible consensus hard state and monotonic fencing boundary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DurableHardState {
    pub current_term: u64,
    pub voted_for: Option<String>,
    pub commit_index: u64,
    pub fencing_token: u64,
}

/// One atomic group-commit batch combining log appends, ordered mutations, optional snapshot
/// publication, and consensus hard-state advancement in a single Redb write transaction.
#[derive(Debug, Clone)]
pub struct GroupCommitBatch<'a> {
    pub hard_state: Option<&'a DurableHardState>,
    pub appends: &'a [AppendRequest],
    pub ordered_batch: Option<&'a AtomicBatchRequest>,
    pub snapshot: Option<(&'a SnapshotRequest, &'a [u8])>,
    pub durability: DurabilityLevel,
}

/// Receipt emitted after a successful single-transaction group-commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupCommitReceipt {
    pub committed_log_records: usize,
    pub committed_ordered_mutations: usize,
    pub committed_snapshot_ref: Option<String>,
    pub hard_state: Option<DurableHardState>,
    pub redb_transactions: u64,
    pub transition: Option<TransitionEnvelope>,
}

fn encode_hard_state(state: &DurableHardState) -> molten_node_host::error::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    push_u64(&mut bytes, state.current_term);
    push_byte(&mut bytes, u8::from(state.voted_for.is_some()));
    if let Some(ref voted_for) = state.voted_for {
        push_blob(&mut bytes, voted_for.as_bytes())?;
    }
    push_u64(&mut bytes, state.commit_index);
    push_u64(&mut bytes, state.fencing_token);
    Ok(bytes)
}

fn decode_hard_state(bytes: &[u8]) -> molten_node_host::error::Result<DurableHardState> {
    let mut cursor = ByteCursor::new(bytes);
    let current_term = cursor.take_u64()?;
    let has_vote = decode_bool(cursor.take_byte()?)?;
    let voted_for = if has_vote { Some(cursor.take_string()?) } else { None };
    let commit_index = cursor.take_u64()?;
    let fencing_token = cursor.take_u64()?;
    cursor.finish()?;
    Ok(DurableHardState {
        current_term,
        voted_for,
        commit_index,
        fencing_token,
    })
}

fn validate_hard_state_monotonicity(
    existing: Option<&DurableHardState>,
    next: &DurableHardState,
) -> molten_node_host::error::Result<()> {
    let Some(prev) = existing else {
        return Ok(());
    };
    if next.current_term < prev.current_term {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "TermFence violation: non-monotonic term regression {} -> {}",
            prev.current_term, next.current_term
        )));
    }
    if next.current_term == prev.current_term
        && let Some(ref prior_vote) = prev.voted_for
        && next.voted_for.as_ref() != Some(prior_vote)
    {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "Raft safety violation: conflicting vote change in term {} ({:?} -> {:?})",
            next.current_term, prev.voted_for, next.voted_for
        )));
    }
    if next.fencing_token < prev.fencing_token {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "TermFence violation: fencing token regression {} -> {}",
            prev.fencing_token, next.fencing_token
        )));
    }
    Ok(())
}

impl RedbDurableStateAdapter {
    /// Read the currently persisted [`DurableHardState`], if any.
    pub fn read_hard_state(&self) -> molten_node_host::error::Result<Option<DurableHardState>> {
        self.admit(AdapterOperation::Read)?;
        let read = self.database.begin_read().map_err(adapter_error)?;
        let table = match read.open_table(HARD_STATE_TABLE) {
            Ok(table) => table,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
            Err(error) => return Err(adapter_error(error)),
        };
        let Some(guard) = table.get(HARD_STATE_KEY).map_err(adapter_error)? else {
            return Ok(None);
        };
        decode_hard_state(guard.value()).map(Some)
    }

    /// Alias for [`Self::commit_batch`] matching the atomic Raft step persistence name.
    pub fn persist_step_atomic(
        &mut self,
        batch: &GroupCommitBatch<'_>,
    ) -> molten_node_host::error::Result<GroupCommitReceipt> {
        self.commit_batch(batch)
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_commit_persists_hard_state_log_ordered_and_snapshot_atomically_and_rejects_term_regression() {
        let workspace = crate::test_support::process_workspace("group-commit-atomic").expect("workspace");
        let profile = crate::tests::profile(DurableAdapterKind::LiveRedb);
        let descriptor = crate::tests::descriptor();

        let entry1_bytes = b"raft-log-entry-1".to_vec();
        let entry2_bytes = b"raft-log-entry-2".to_vec();
        let val_bytes = b"kv-state-value".to_vec();
        let snap_bytes = b"snapshot-payload-v1".to_vec();
        let snap_ref = blake3_ref(b"snapshot-id-1");
        let snap_content_ref = blake3_ref(&snap_bytes);

        let appends = vec![
            AppendRequest {
                adapter_id: descriptor.adapter_id.clone(),
                namespace_id: descriptor.namespace_id.clone(),
                generation: descriptor.generation,
                expected_sequence: 0,
                value: entry1_bytes.clone(),
                value_ref: blake3_ref(&entry1_bytes),
                durability: DurabilityLevel::MachineLoss,
            },
            AppendRequest {
                adapter_id: descriptor.adapter_id.clone(),
                namespace_id: descriptor.namespace_id.clone(),
                generation: descriptor.generation,
                expected_sequence: 1,
                value: entry2_bytes.clone(),
                value_ref: blake3_ref(&entry2_bytes),
                durability: DurabilityLevel::MachineLoss,
            },
        ];
        let ordered_batch = AtomicBatchRequest {
            domain: descriptor.atomicity_domain.clone(),
            generation: descriptor.generation,
            mutations: vec![OrderedMutation::Put {
                key: b"state:k1".to_vec(),
                value: val_bytes.clone(),
                value_ref: blake3_ref(&val_bytes),
                precondition: ValuePrecondition::Missing,
            }],
            durability: DurabilityLevel::MachineLoss,
        };
        let snapshot_req = SnapshotRequest {
            kind: SnapshotKind::Snapshot,
            snapshot_ref: snap_ref.clone(),
            content_ref: snap_content_ref.clone(),
            generation: descriptor.generation,
            covered_log_sequence: Some(1),
            ordered_state_ref: blake3_ref(b"ordered-state-2"),
            durability: DurabilityLevel::MachineLoss,
        };
        let hard_t3 = DurableHardState {
            current_term: 3,
            voted_for: Some("voter-aspen1".to_owned()),
            commit_index: 1,
            fencing_token: (3u64 << 32) | 1,
        };

        {
            let mut adapter =
                RedbDurableStateAdapter::open(&workspace, profile.clone(), descriptor.clone()).expect("open adapter");
            let receipt = adapter
                .persist_step_atomic(&GroupCommitBatch {
                    hard_state: Some(&hard_t3),
                    appends: &appends,
                    ordered_batch: Some(&ordered_batch),
                    snapshot: Some((&snapshot_req, &snap_bytes)),
                    durability: DurabilityLevel::MachineLoss,
                })
                .expect("atomic group commit succeeds");
            assert_eq!(receipt.redb_transactions, 1);
            assert_eq!(receipt.committed_log_records, 2);
            assert_eq!(receipt.committed_ordered_mutations, 1);
            assert_eq!(receipt.committed_snapshot_ref.as_deref(), Some(snap_ref.as_str()));
            assert_eq!(adapter.read_hard_state().expect("read hard state"), Some(hard_t3.clone()));

            // Reject non-monotonic term regression (term 2 < 3).
            let regressed_term = DurableHardState {
                current_term: 2,
                ..hard_t3.clone()
            };
            assert!(
                adapter
                    .commit_batch(&GroupCommitBatch {
                        hard_state: Some(&regressed_term),
                        appends: &[],
                        ordered_batch: None,
                        snapshot: None,
                        durability: DurabilityLevel::MachineLoss,
                    })
                    .is_err(),
                "term regression must fail closed"
            );

            // Reject double-vote in same term 3.
            let double_vote = DurableHardState {
                voted_for: Some("voter-aspen2".to_owned()),
                ..hard_t3.clone()
            };
            assert!(
                adapter
                    .commit_batch(&GroupCommitBatch {
                        hard_state: Some(&double_vote),
                        appends: &[],
                        ordered_batch: None,
                        snapshot: None,
                        durability: DurabilityLevel::MachineLoss,
                    })
                    .is_err(),
                "conflicting same-term vote must fail closed"
            );

            // Reject fencing token regression.
            let regressed_fence = DurableHardState {
                fencing_token: 1,
                ..hard_t3.clone()
            };
            assert!(
                adapter
                    .commit_batch(&GroupCommitBatch {
                        hard_state: Some(&regressed_fence),
                        appends: &[],
                        ordered_batch: None,
                        snapshot: None,
                        durability: DurabilityLevel::MachineLoss,
                    })
                    .is_err(),
                "TermFence regression must fail closed"
            );

            // Reject commit_index beyond durable log/snapshot sequence.
            let over_commit = DurableHardState {
                commit_index: 99,
                ..hard_t3.clone()
            };
            assert!(
                adapter
                    .commit_batch(&GroupCommitBatch {
                        hard_state: Some(&over_commit),
                        appends: &[],
                        ordered_batch: None,
                        snapshot: None,
                        durability: DurabilityLevel::MachineLoss,
                    })
                    .is_err(),
                "commit_index beyond durable sequence must fail closed"
            );

            // Reject tampered snapshot bytes.
            assert!(
                adapter
                    .commit_batch(&GroupCommitBatch {
                        hard_state: Some(&hard_t3),
                        appends: &[],
                        ordered_batch: None,
                        snapshot: Some((&snapshot_req, b"tampered-bytes")),
                        durability: DurabilityLevel::MachineLoss,
                    })
                    .is_err(),
                "tampered snapshot bytes must fail closed"
            );
        }

        // Reopen from disk and verify everything survived atomically!
        let reopened = RedbDurableStateAdapter::open(&workspace, profile, descriptor).expect("reopen adapter");
        assert_eq!(reopened.health(), AdapterHealth::Serving);
        assert_eq!(reopened.state().durable_log.len(), 2);
        assert!(reopened.state().ordered.contains_key(b"state:k1".as_slice()));
        assert!(reopened.state().snapshots.contains_key(&snap_ref));
        assert_eq!(reopened.read_hard_state().expect("reopened hard state"), Some(hard_t3));
    }
}
