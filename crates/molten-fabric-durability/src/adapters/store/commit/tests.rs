use crate::adapters::*;

struct AtomicBatchFixture {
    appends: Vec<AppendRequest>,
    ordered_batch: AtomicBatchRequest,
    snapshot_req: SnapshotRequest,
    snap_bytes: Vec<u8>,
    snap_ref: String,
    hard_t3: DurableHardState,
}

fn build_atomic_fixture(descriptor: &DurableNamespaceDescriptor) -> AtomicBatchFixture {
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
        content_ref: snap_content_ref,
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
    assert_eq!(appends.len(), 2);
    assert_eq!(snapshot_req.content_ref, blake3_ref(&snap_bytes));
    AtomicBatchFixture {
        appends,
        ordered_batch,
        snapshot_req,
        snap_bytes,
        snap_ref,
        hard_t3,
    }
}

fn assert_hard_state_rejected(adapter: &mut RedbDurableStateAdapter, hard_state: &DurableHardState, msg: &str) {
    assert!(
        adapter
            .commit_batch(&GroupCommitBatch {
                hard_state: Some(hard_state),
                appends: &[],
                ordered_batch: None,
                snapshot: None,
                durability: DurabilityLevel::MachineLoss,
            })
            .is_err(),
        "{msg}"
    );
}

fn assert_fail_closed_rejections(adapter: &mut RedbDurableStateAdapter, fixture: &AtomicBatchFixture) {
    let regressed_term = DurableHardState {
        current_term: 2,
        ..fixture.hard_t3.clone()
    };
    assert_hard_state_rejected(adapter, &regressed_term, "term regression must fail closed");

    let double_vote = DurableHardState {
        voted_for: Some("voter-aspen2".to_owned()),
        ..fixture.hard_t3.clone()
    };
    assert_hard_state_rejected(adapter, &double_vote, "conflicting same-term vote must fail closed");

    let regressed_fence = DurableHardState {
        fencing_token: 1,
        ..fixture.hard_t3.clone()
    };
    assert_hard_state_rejected(adapter, &regressed_fence, "TermFence regression must fail closed");

    let over_commit = DurableHardState {
        commit_index: 99,
        ..fixture.hard_t3.clone()
    };
    assert_hard_state_rejected(adapter, &over_commit, "commit_index beyond durable sequence must fail closed");

    assert!(
        adapter
            .commit_batch(&GroupCommitBatch {
                hard_state: Some(&fixture.hard_t3),
                appends: &[],
                ordered_batch: None,
                snapshot: Some((&fixture.snapshot_req, b"tampered-bytes")),
                durability: DurabilityLevel::MachineLoss,
            })
            .is_err(),
        "tampered snapshot bytes must fail closed"
    );
    assert_eq!(adapter.read_hard_state().expect("hard state unchanged"), Some(fixture.hard_t3.clone()));
}

#[test]
fn group_commit_persists_hard_state_log_ordered_and_snapshot_atomically_and_rejects_term_regression() {
    let workspace = crate::test_support::process_workspace("group-commit-atomic").expect("workspace");
    let profile = crate::tests::profile(DurableAdapterKind::LiveRedb);
    let descriptor = crate::tests::descriptor();
    let fixture = build_atomic_fixture(&descriptor);

    {
        let mut adapter =
            RedbDurableStateAdapter::open(&workspace, profile.clone(), descriptor.clone()).expect("open adapter");
        let receipt = adapter
            .persist_step_atomic(&GroupCommitBatch {
                hard_state: Some(&fixture.hard_t3),
                appends: &fixture.appends,
                ordered_batch: Some(&fixture.ordered_batch),
                snapshot: Some((&fixture.snapshot_req, &fixture.snap_bytes)),
                durability: DurabilityLevel::MachineLoss,
            })
            .expect("atomic group commit succeeds");
        assert_eq!(receipt.redb_transactions, 1);
        assert_eq!(receipt.committed_log_records, 2);
        assert_eq!(receipt.committed_ordered_mutations, 1);
        assert_eq!(receipt.committed_snapshot_ref.as_deref(), Some(fixture.snap_ref.as_str()));
        assert_eq!(adapter.read_hard_state().expect("read hard state"), Some(fixture.hard_t3.clone()));

        assert_fail_closed_rejections(&mut adapter, &fixture);
    }

    let reopened = RedbDurableStateAdapter::open(&workspace, profile, descriptor).expect("reopen adapter");
    assert_eq!(reopened.health(), AdapterHealth::Serving);
    assert_eq!(reopened.state().durable_log.len(), 2);
    assert!(reopened.state().ordered.contains_key(b"state:k1".as_slice()));
    assert!(reopened.state().snapshots.contains_key(&fixture.snap_ref));
    assert_eq!(reopened.read_hard_state().expect("reopened hard state"), Some(fixture.hard_t3));
}
