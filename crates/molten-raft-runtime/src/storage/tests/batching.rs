//! Atomic step-commit durability and invariant-rejection unit tests for
//! [`super::super::RedbLogStore`].

fn sample_entry(
    position: molten_raft_core::model::LogPosition,
    req: &str,
    command_ref: String,
) -> molten_raft_core::model::ReplicatedEntry {
    molten_raft_core::model::ReplicatedEntry {
        index: position.index,
        term: position.term,
        request_ref: crate::naming::labeled_ref(crate::naming::RefDomain("req"), req),
        command_ref,
        command_schema_ref: crate::naming::labeled_ref(crate::naming::RefDomain("schema"), "kv.v1"),
    }
}

fn assert_hard_state_rejected(
    store: &super::super::RedbLogStore,
    hard_state: &super::super::PersistedHardState,
    reason: &str,
) {
    let empty_payloads = std::collections::BTreeMap::new();
    let res = store.persist_step_atomic(&super::super::LogStepBatch {
        truncate_from: None,
        entries: &[],
        payloads: &empty_payloads,
        snapshot: None,
        hard_state: Some(hard_state),
    });
    assert!(res.is_err(), "{reason}");
}

fn assert_entries_rejected(
    store: &super::super::RedbLogStore,
    entries: &[molten_raft_core::model::ReplicatedEntry],
    payloads: &std::collections::BTreeMap<String, Vec<u8>>,
    hard_state: &super::super::PersistedHardState,
) {
    let res = store.persist_step_atomic(&super::super::LogStepBatch {
        truncate_from: None,
        entries,
        payloads,
        snapshot: None,
        hard_state: Some(hard_state),
    });
    assert!(res.is_err(), "invalid entry batch must fail closed");
}

fn verify_second_atomic_snapshot_batch(
    dir: &std::path::Path,
    reopened: super::super::RedbLogStore,
    pruned_ref: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let p3 = b"cmd-payload-3".to_vec();
    let ref3 = crate::naming::content_ref_bytes(&p3);
    let mut payloads2 = std::collections::BTreeMap::new();
    payloads2.insert(ref3.clone(), p3.clone());
    let entry3 = vec![sample_entry(
        molten_raft_core::model::LogPosition { index: 3, term: 3 },
        "3",
        ref3.clone(),
    )];
    let snap_bytes = b"snapshot-at-idx-1".to_vec();
    let snap = super::sample_snapshot(1, &snap_bytes);
    let hard3 = super::super::PersistedHardState {
        current_term: 3,
        voted_for: Some("voter-b".to_owned()),
        commit_index: 3,
        last_applied: 2,
        highest_fencing_token: (3u64 << 32) | 3,
        seeded: true,
        ..super::super::PersistedHardState::default()
    };
    let commits2 = reopened.persist_step_atomic(&super::super::LogStepBatch {
        truncate_from: None,
        entries: &entry3,
        payloads: &payloads2,
        snapshot: Some(super::super::AtomicSnapshotWrite {
            snapshot: &snap,
            bytes: &snap_bytes,
            retain_suffix: true,
        }),
        hard_state: Some(&hard3),
    })?;
    assert_eq!(commits2, 1);

    drop(reopened);
    let final_store = super::super::RedbLogStore::open(dir)?;
    let final_loaded = final_store.load()?;
    assert_eq!(final_loaded.hard_state, Some(hard3));
    assert_eq!(final_loaded.snapshot.as_ref().map(|(s, _)| s.last_included_index), Some(1));
    assert_eq!(final_loaded.log.iter().map(|e| e.index).collect::<Vec<_>>(), vec![2, 3]);
    assert!(!final_loaded.payloads.contains_key(pruned_ref), "compacted payload for idx 1 must be pruned");
    assert_eq!(final_loaded.payloads.get(&ref3), Some(&p3));
    Ok(())
}

#[test]
fn atomic_group_commit_persists_hard_state_log_and_snapshot_in_one_txn_and_survives_reopen()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let p1 = b"cmd-payload-1".to_vec();
    let p2 = b"cmd-payload-2".to_vec();
    let ref1 = crate::naming::content_ref_bytes(&p1);
    let ref2 = crate::naming::content_ref_bytes(&p2);
    let mut payloads = std::collections::BTreeMap::new();
    payloads.insert(ref1.clone(), p1.clone());
    payloads.insert(ref2.clone(), p2.clone());

    let entries = vec![
        sample_entry(molten_raft_core::model::LogPosition { index: 1, term: 2 }, "1", ref1.clone()),
        sample_entry(molten_raft_core::model::LogPosition { index: 2, term: 2 }, "2", ref2.clone()),
    ];
    let hard = super::super::PersistedHardState {
        current_term: 2,
        voted_for: Some("voter-a".to_owned()),
        commit_index: 2,
        last_applied: 0,
        highest_fencing_token: (2u64 << 32) | 1,
        seeded: true,
        ..super::super::PersistedHardState::default()
    };

    {
        let store = super::super::RedbLogStore::open(dir.path())?;
        assert_eq!(store.commit_count(), 0);
        let commits = store.commit_batch(&super::super::LogStepBatch {
            truncate_from: None,
            entries: &entries,
            payloads: &payloads,
            snapshot: None,
            hard_state: Some(&hard),
        })?;
        assert_eq!(commits, 1, "entries + hard_state + commit must commit in 1 single Redb txn");
        assert_eq!(store.commit_count(), 1);
    }

    let reopened = super::super::RedbLogStore::open(dir.path())?;
    let loaded = reopened.load()?;
    assert_eq!(loaded.hard_state, Some(hard));
    assert_eq!(loaded.log.len(), 2);
    assert_eq!(loaded.payloads.get(&ref1), Some(&p1));
    assert_eq!(loaded.payloads.get(&ref2), Some(&p2));

    verify_second_atomic_snapshot_batch(dir.path(), reopened, &ref1)
}

#[test]
fn atomic_group_commit_rejects_term_regression_double_vote_and_tampered_batches()
-> Result<(), Box<dyn std::error::Error>> {
    let store = super::super::RedbLogStore::in_memory()?;
    let p1 = b"valid-entry-1".to_vec();
    let ref1 = crate::naming::content_ref_bytes(&p1);
    let mut payloads = std::collections::BTreeMap::new();
    payloads.insert(ref1.clone(), p1);
    let entry1 = vec![sample_entry(
        molten_raft_core::model::LogPosition { index: 1, term: 5 },
        "1",
        ref1.clone(),
    )];
    let hard_t5 = super::super::PersistedHardState {
        current_term: 5,
        voted_for: Some("voter-a".to_owned()),
        commit_index: 1,
        last_applied: 0,
        highest_fencing_token: (5u64 << 32) | 1,
        term_fencing_token: Some((5u64 << 32) | 1),
        ..super::super::PersistedHardState::default()
    };
    let _ = store.persist_step_atomic(&super::super::LogStepBatch {
        truncate_from: None,
        entries: &entry1,
        payloads: &payloads,
        snapshot: None,
        hard_state: Some(&hard_t5),
    })?;
    let baseline_commits = store.commit_count();

    assert_hard_state_rejected(
        &store,
        &super::super::PersistedHardState {
            current_term: 4,
            ..hard_t5.clone()
        },
        "term regression must fail closed",
    );
    assert_hard_state_rejected(
        &store,
        &super::super::PersistedHardState {
            voted_for: Some("voter-b".to_owned()),
            ..hard_t5.clone()
        },
        "same-term double-vote must fail closed",
    );
    assert_hard_state_rejected(
        &store,
        &super::super::PersistedHardState {
            highest_fencing_token: (4u64 << 32) | 1,
            ..hard_t5.clone()
        },
        "TermFence regression must fail closed",
    );
    assert_hard_state_rejected(
        &store,
        &super::super::PersistedHardState {
            commit_index: 99,
            ..hard_t5.clone()
        },
        "commit_index beyond durable log must fail closed",
    );

    let mut tampered = std::collections::BTreeMap::new();
    tampered.insert(ref1.clone(), b"corrupted-bytes".to_vec());
    assert_entries_rejected(
        &store,
        &[sample_entry(
            molten_raft_core::model::LogPosition { index: 2, term: 5 },
            "2",
            ref1,
        )],
        &tampered,
        &hard_t5,
    );

    let bad_order = [
        molten_raft_core::model::ReplicatedEntry::leader_noop(molten_raft_core::model::LogPosition {
            index: 3,
            term: 5,
        }),
        molten_raft_core::model::ReplicatedEntry::leader_noop(molten_raft_core::model::LogPosition {
            index: 2,
            term: 5,
        }),
    ];
    assert_entries_rejected(&store, &bad_order, &std::collections::BTreeMap::new(), &hard_t5);

    assert_eq!(store.commit_count(), baseline_commits);
    let loaded = store.load()?;
    assert_eq!(loaded.hard_state, Some(hard_t5));
    assert_eq!(loaded.log.len(), 1);
    Ok(())
}
