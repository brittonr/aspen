use std::io::Read;
use std::io::Seek;
use std::io::Write;

fn sample_snapshot(index: u64, bytes: &[u8]) -> molten_raft_core::model::ReplicaSnapshot {
    molten_raft_core::model::ReplicaSnapshot {
        snapshot_ref: format!("snap:{index}"),
        group_binding_ref: "group:test".to_owned(),
        membership_ref: "member:test".to_owned(),
        config_epoch: 1,
        fencing_epoch: 1,
        last_included_index: index,
        last_included_term: 1,
        application_state_ref: crate::identity::content_ref_bytes(bytes),
        completed_requests: std::collections::BTreeMap::new(),
    }
}

#[test]
fn has_persisted_state_checks_hard_state_without_loading_snapshot() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    assert!(!super::RedbRaftStore::has_persisted_state(dir.path())?);

    {
        let _store = super::RedbRaftStore::open(dir.path())?;
    }
    assert!(!super::RedbRaftStore::has_persisted_state(dir.path())?);

    {
        let store = super::RedbRaftStore::open(dir.path())?;
        let bytes = vec![0xAB; 512 * 1024];
        let snapshot = sample_snapshot(1, &bytes);
        let hard_state = super::PersistedHardState {
            current_term: 1,
            commit_index: 1,
            last_applied: 1,
            ..super::PersistedHardState::default()
        };
        store.persist_snapshot(&snapshot, &bytes, false, &hard_state)?;
    }
    assert!(super::RedbRaftStore::has_persisted_state(dir.path())?);

    // Corrupt snapshot bytes so `load()` would fail, proving `has_persisted_state`
    // only inspects `KEY_HARD_STATE` and never loads snapshot bytes.
    {
        let db = redb::Database::open(dir.path().join("raft.redb"))?;
        let write = db.begin_write()?;
        {
            let mut meta = write.open_table(super::META_TABLE)?;
            let _ = meta.insert(super::KEY_SNAPSHOT_BYTES, b"corrupted".as_slice())?;
        }
        write.commit()?;
    }
    assert!(super::RedbRaftStore::has_persisted_state(dir.path())?);

    let store = super::RedbRaftStore::open(dir.path())?;
    assert!(store.load().is_err());
    Ok(())
}

#[test]
fn persist_snapshot_compacts_redb_file_size() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = super::RedbRaftStore::open(dir.path())?;

    let payload_len = 2 * 1024 * 1024;
    let iterations = 12u64;
    for i in 1..=iterations {
        let bytes = vec![u8::try_from(i)?; payload_len];
        let snapshot = sample_snapshot(i, &bytes);
        let hard_state = super::PersistedHardState {
            current_term: 1,
            commit_index: i,
            last_applied: i,
            ..super::PersistedHardState::default()
        };
        store.persist_snapshot(&snapshot, &bytes, false, &hard_state)?;
    }
    drop(store);

    let db_size = std::fs::metadata(dir.path().join("raft.redb"))?.len();
    let max_expected_bytes = 12 * 1024 * 1024;
    assert!(
        db_size < max_expected_bytes,
        "expected compacted raft.redb to stay below {max_expected_bytes} bytes, got {db_size} bytes"
    );
    Ok(())
}

#[test]
fn load_metadata_defers_blob_reads_and_on_demand_loaders_verify_blake3() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = super::RedbRaftStore::open(dir.path())?;

    let snap_bytes = vec![0x5A; 256 * 1024];
    let seed_bytes = vec![0xA5; 128 * 1024];
    let seed_ref = crate::identity::content_ref_bytes(&seed_bytes);
    let snapshot = sample_snapshot(7, &snap_bytes);
    let hard_state = super::PersistedHardState {
        current_term: 2,
        commit_index: 7,
        last_applied: 7,
        seeded: true,
        ..super::PersistedHardState::default()
    };

    store.save_genesis_seed_parts(7, 2, &seed_ref, &seed_bytes, &hard_state)?;
    store.persist_snapshot(&snapshot, &snap_bytes, false, &hard_state)?;

    let meta = store.load_metadata()?;
    assert!(meta.has_genesis_seed);
    assert_eq!(meta.snapshot.as_ref().map(|s| s.last_included_index), Some(7));
    assert_eq!(store.load_snapshot_bytes()?, Some(snap_bytes));
    let loaded_seed = store.load_genesis_seed()?.ok_or("genesis seed missing")?;
    assert_eq!(loaded_seed.snapshot_index, 7);
    assert_eq!(loaded_seed.application_state_ref, seed_ref);
    assert_eq!(loaded_seed.bytes, seed_bytes);

    drop(store);
    {
        let db = redb::Database::open(dir.path().join("raft.redb"))?;
        let write = db.begin_write()?;
        {
            let mut meta_tbl = write.open_table(super::META_TABLE)?;
            let _ = meta_tbl.insert(super::KEY_SNAPSHOT_BYTES, b"tampered".as_slice())?;
        }
        write.commit()?;
    }

    let reopened = super::RedbRaftStore::open(dir.path())?;
    // Metadata load checks key consistency without reading/hashing the blob.
    assert!(reopened.load_metadata()?.snapshot.is_some());
    // On-demand blob load fails closed on BLAKE3 mismatch.
    assert!(reopened.load_snapshot_bytes().is_err());
    Ok(())
}

#[test]
fn has_persisted_state_repairs_unclean_redb_shutdown() -> Result<(), Box<dyn std::error::Error>> {
    // Redb v4 super-header layout: 9-byte magic followed by the god byte at offset 9.
    const REDB_GOD_BYTE_OFFSET: u64 = 9;
    const REDB_RECOVERY_REQUIRED_BIT: u8 = 0x02;
    const REDB_TWO_PHASE_COMMIT_BIT: u8 = 0x04;

    let dir = tempfile::tempdir()?;
    let expected_hard_state = super::PersistedHardState {
        current_term: 7,
        voted_for: Some("voter-aspen1".to_owned()),
        commit_index: 42,
        last_applied: 42,
        highest_fencing_token: 9,
        seeded: true,
        applied_commits: 42,
        ..super::PersistedHardState::default()
    };
    {
        let store = super::RedbRaftStore::open(dir.path())?;
        store.save_hard_state(&expected_hard_state)?;
    }

    // Simulate an unclean shutdown (crash or ENOSPC mid-transaction) by marking the
    // Redb god byte as needing crash recovery.
    let db_path = dir.path().join("raft.redb");
    {
        let mut file = std::fs::OpenOptions::new().read(true).write(true).open(&db_path)?;
        let _ = file.seek(std::io::SeekFrom::Start(REDB_GOD_BYTE_OFFSET))?;
        let mut god_byte = 0u8;
        file.read_exact(std::slice::from_mut(&mut god_byte))?;
        god_byte |= REDB_RECOVERY_REQUIRED_BIT;
        god_byte &= !REDB_TWO_PHASE_COMMIT_BIT;
        let _ = file.seek(std::io::SeekFrom::Start(REDB_GOD_BYTE_OFFSET))?;
        file.write_all(std::slice::from_ref(&god_byte))?;
        file.sync_all()?;
    }

    // Confirm `open_read_only` actually fails with `RepairAborted` before probing.
    let read_only_probe =
        redb::Database::builder().set_cache_size(super::PROBE_REDB_CACHE_BYTES).open_read_only(&db_path);
    assert!(
        matches!(read_only_probe, Err(redb::DatabaseError::RepairAborted)),
        "expected open_read_only to return DatabaseError::RepairAborted on unclean shutdown"
    );

    // `has_persisted_state` must fall back to read-write open, repair cleanly, and report true.
    assert!(super::RedbRaftStore::has_persisted_state(dir.path())?);

    // Subsequent open and load must recover the exact persisted hard state with zero data loss.
    let recovered = super::RedbRaftStore::open(dir.path())?;
    let loaded = recovered.load()?;
    assert_eq!(loaded.hard_state, Some(expected_hard_state));
    Ok(())
}

#[test]
fn has_persisted_state_fails_closed_on_corrupt_redb_file() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let db_path = dir.path().join("raft.redb");
    std::fs::write(&db_path, vec![0xDE; 512])?;

    let read_only_probe =
        redb::Database::builder().set_cache_size(super::PROBE_REDB_CACHE_BYTES).open_read_only(&db_path);
    assert!(
        matches!(read_only_probe, Err(redb::DatabaseError::Storage(_))),
        "expected corrupt magic/header to return DatabaseError::Storage"
    );

    let probe_result = super::RedbRaftStore::has_persisted_state(dir.path());
    assert!(
        matches!(probe_result, Err(crate::node::RuntimeError::Storage(_))),
        "expected has_persisted_state to fail closed on corrupt raft.redb"
    );
    Ok(())
}

#[test]
fn atomic_group_commit_persists_hard_state_log_and_snapshot_in_one_txn_and_survives_reopen()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let p1 = b"cmd-payload-1".to_vec();
    let p2 = b"cmd-payload-2".to_vec();
    let ref1 = crate::identity::content_ref_bytes(&p1);
    let ref2 = crate::identity::content_ref_bytes(&p2);
    let mut payloads = std::collections::BTreeMap::new();
    payloads.insert(ref1.clone(), p1.clone());
    payloads.insert(ref2.clone(), p2.clone());

    let entries = vec![
        molten_raft_core::model::ReplicatedEntry {
            index: 1,
            term: 2,
            request_ref: crate::identity::labeled_ref("req", "1"),
            command_ref: ref1.clone(),
            command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
        },
        molten_raft_core::model::ReplicatedEntry {
            index: 2,
            term: 2,
            request_ref: crate::identity::labeled_ref("req", "2"),
            command_ref: ref2.clone(),
            command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
        },
    ];
    let hard = super::PersistedHardState {
        current_term: 2,
        voted_for: Some("voter-a".to_owned()),
        commit_index: 2,
        last_applied: 0,
        highest_fencing_token: (2u64 << 32) | 1,
        seeded: true,
        ..super::PersistedHardState::default()
    };

    {
        let store = super::RedbRaftStore::open(dir.path())?;
        assert_eq!(store.commit_count(), 0);
        let commits = store.commit_batch(&super::RaftStepBatch {
            truncate_from: None,
            entries: &entries,
            payloads: &payloads,
            snapshot: None,
            hard_state: Some(&hard),
        })?;
        assert_eq!(commits, 1, "entries + hard_state + commit must commit in 1 single Redb txn");
        assert_eq!(store.commit_count(), 1);
    }

    // Reopen from disk and verify full state survived atomically.
    let reopened = super::RedbRaftStore::open(dir.path())?;
    let loaded = reopened.load()?;
    assert_eq!(loaded.hard_state, Some(hard.clone()));
    assert_eq!(loaded.log.len(), 2);
    assert_eq!(loaded.payloads.get(&ref1), Some(&p1));
    assert_eq!(loaded.payloads.get(&ref2), Some(&p2));

    // Second atomic batch: install snapshot covering index 1 while appending index 3 & advancing term
    // 3.
    let p3 = b"cmd-payload-3".to_vec();
    let ref3 = crate::identity::content_ref_bytes(&p3);
    let mut payloads2 = std::collections::BTreeMap::new();
    payloads2.insert(ref3.clone(), p3.clone());
    let entry3 = vec![molten_raft_core::model::ReplicatedEntry {
        index: 3,
        term: 3,
        request_ref: crate::identity::labeled_ref("req", "3"),
        command_ref: ref3.clone(),
        command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
    }];
    let snap_bytes = b"snapshot-at-idx-1".to_vec();
    let snap = sample_snapshot(1, &snap_bytes);
    let hard3 = super::PersistedHardState {
        current_term: 3,
        voted_for: Some("voter-b".to_owned()),
        commit_index: 3,
        last_applied: 2,
        highest_fencing_token: (3u64 << 32) | 3,
        seeded: true,
        ..super::PersistedHardState::default()
    };
    let commits2 = reopened.persist_step_atomic(&super::RaftStepBatch {
        truncate_from: None,
        entries: &entry3,
        payloads: &payloads2,
        snapshot: Some(super::AtomicSnapshotWrite {
            snapshot: &snap,
            bytes: &snap_bytes,
            retain_suffix: true,
        }),
        hard_state: Some(&hard3),
    })?;
    assert_eq!(commits2, 1);

    drop(reopened);
    let final_store = super::RedbRaftStore::open(dir.path())?;
    let final_loaded = final_store.load()?;
    assert_eq!(final_loaded.hard_state, Some(hard3));
    assert_eq!(final_loaded.snapshot.as_ref().map(|(s, _)| s.last_included_index), Some(1));
    assert_eq!(final_loaded.log.iter().map(|e| e.index).collect::<Vec<_>>(), vec![2, 3]);
    assert!(!final_loaded.payloads.contains_key(&ref1), "compacted payload for idx 1 must be pruned");
    assert_eq!(final_loaded.payloads.get(&ref3), Some(&p3));
    Ok(())
}

#[test]
fn atomic_group_commit_rejects_term_regression_double_vote_and_tampered_batches()
-> Result<(), Box<dyn std::error::Error>> {
    let store = super::RedbRaftStore::in_memory()?;
    let p1 = b"valid-entry-1".to_vec();
    let ref1 = crate::identity::content_ref_bytes(&p1);
    let mut payloads = std::collections::BTreeMap::new();
    payloads.insert(ref1.clone(), p1);
    let entry1 = vec![molten_raft_core::model::ReplicatedEntry {
        index: 1,
        term: 5,
        request_ref: crate::identity::labeled_ref("req", "1"),
        command_ref: ref1.clone(),
        command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
    }];
    let hard_t5 = super::PersistedHardState {
        current_term: 5,
        voted_for: Some("voter-a".to_owned()),
        commit_index: 1,
        last_applied: 0,
        highest_fencing_token: (5u64 << 32) | 1,
        term_fencing_token: Some((5u64 << 32) | 1),
        ..super::PersistedHardState::default()
    };
    let _ = store.persist_step_atomic(&super::RaftStepBatch {
        truncate_from: None,
        entries: &entry1,
        payloads: &payloads,
        snapshot: None,
        hard_state: Some(&hard_t5),
    })?;
    let baseline_commits = store.commit_count();

    // 1. Reject non-monotonic term regression (term 4 < 5).
    let regressed_term = super::PersistedHardState {
        current_term: 4,
        ..hard_t5.clone()
    };
    assert!(
        store
            .persist_step_atomic(&super::RaftStepBatch {
                truncate_from: None,
                entries: &[],
                payloads: &std::collections::BTreeMap::new(),
                snapshot: None,
                hard_state: Some(&regressed_term),
            })
            .is_err(),
        "term regression must fail closed"
    );

    // 2. Reject conflicting double-vote in same term 5.
    let double_vote = super::PersistedHardState {
        voted_for: Some("voter-b".to_owned()),
        ..hard_t5.clone()
    };
    assert!(
        store
            .persist_step_atomic(&super::RaftStepBatch {
                truncate_from: None,
                entries: &[],
                payloads: &std::collections::BTreeMap::new(),
                snapshot: None,
                hard_state: Some(&double_vote),
            })
            .is_err(),
        "same-term double-vote must fail closed"
    );

    // 3. Reject fencing-token regression (TermFence).
    let regressed_fence = super::PersistedHardState {
        highest_fencing_token: (4u64 << 32) | 1,
        ..hard_t5.clone()
    };
    assert!(
        store
            .persist_step_atomic(&super::RaftStepBatch {
                truncate_from: None,
                entries: &[],
                payloads: &std::collections::BTreeMap::new(),
                snapshot: None,
                hard_state: Some(&regressed_fence),
            })
            .is_err(),
        "TermFence regression must fail closed"
    );

    // 4. Reject commit_index > durable log index (W7 invariant).
    let over_commit = super::PersistedHardState {
        commit_index: 99,
        ..hard_t5.clone()
    };
    assert!(
        store
            .persist_step_atomic(&super::RaftStepBatch {
                truncate_from: None,
                entries: &[],
                payloads: &std::collections::BTreeMap::new(),
                snapshot: None,
                hard_state: Some(&over_commit),
            })
            .is_err(),
        "commit_index beyond durable log must fail closed"
    );

    // 5. Reject tampered command payload digest.
    let mut tampered_payloads = std::collections::BTreeMap::new();
    tampered_payloads.insert(ref1.clone(), b"corrupted-bytes".to_vec());
    let entry2 = vec![molten_raft_core::model::ReplicatedEntry {
        index: 2,
        term: 5,
        request_ref: crate::identity::labeled_ref("req", "2"),
        command_ref: ref1.clone(),
        command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
    }];
    assert!(
        store
            .persist_step_atomic(&super::RaftStepBatch {
                truncate_from: None,
                entries: &entry2,
                payloads: &tampered_payloads,
                snapshot: None,
                hard_state: Some(&hard_t5),
            })
            .is_err(),
        "tampered payload digest must fail closed"
    );

    // 6. Reject non-monotonic log entry indices in batch.
    let bad_order = vec![
        molten_raft_core::model::ReplicatedEntry::leader_noop(3, 5),
        molten_raft_core::model::ReplicatedEntry::leader_noop(2, 5),
    ];
    assert!(
        store
            .persist_step_atomic(&super::RaftStepBatch {
                truncate_from: None,
                entries: &bad_order,
                payloads: &std::collections::BTreeMap::new(),
                snapshot: None,
                hard_state: Some(&hard_t5),
            })
            .is_err(),
        "non-monotonic log batch must fail closed"
    );

    // Prior persisted state must remain completely untouched with zero extra commits!
    assert_eq!(store.commit_count(), baseline_commits);
    let loaded = store.load()?;
    assert_eq!(loaded.hard_state, Some(hard_t5));
    assert_eq!(loaded.log.len(), 1);
    Ok(())
}
