use crate::adapters::*;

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
