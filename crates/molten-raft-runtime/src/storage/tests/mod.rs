//! Persistence, compaction, metadata, and crash-repair unit tests for [`super::RedbLogStore`].

mod batching;

use std::io::Read;
use std::io::Seek;
use std::io::Write;

pub(super) fn sample_snapshot(index: u64, bytes: &[u8]) -> molten_raft_core::model::ReplicaSnapshot {
    molten_raft_core::model::ReplicaSnapshot {
        snapshot_ref: format!("snap:{index}"),
        group_binding_ref: "group:test".to_owned(),
        membership_ref: "member:test".to_owned(),
        config_epoch: 1,
        fencing_epoch: 1,
        last_included_index: index,
        last_included_term: 1,
        application_state_ref: crate::naming::content_ref_bytes(bytes),
        completed_requests: std::collections::BTreeMap::new(),
    }
}

#[test]
fn has_persisted_state_checks_hard_state_without_loading_snapshot() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    assert!(!super::RedbLogStore::has_persisted_state(dir.path())?);

    {
        let _store = super::RedbLogStore::open(dir.path())?;
    }
    assert!(!super::RedbLogStore::has_persisted_state(dir.path())?);

    {
        let store = super::RedbLogStore::open(dir.path())?;
        let bytes = vec![0xAB; 512 * 1024];
        let snapshot = sample_snapshot(1, &bytes);
        let hard_state = super::PersistedHardState {
            current_term: 1,
            commit_index: 1,
            last_applied: 1,
            ..super::PersistedHardState::default()
        };
        store.persist_snapshot(&snapshot, &bytes, super::LogSuffixRetention::TruncateSuffix, &hard_state)?;
    }
    assert!(super::RedbLogStore::has_persisted_state(dir.path())?);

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
    assert!(super::RedbLogStore::has_persisted_state(dir.path())?);

    let store = super::RedbLogStore::open(dir.path())?;
    assert!(store.load().is_err());
    Ok(())
}

#[test]
fn persist_snapshot_compacts_redb_file_size() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = super::RedbLogStore::open(dir.path())?;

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
        store.persist_snapshot(&snapshot, &bytes, super::LogSuffixRetention::TruncateSuffix, &hard_state)?;
    }
    drop(store);

    let db_size_bytes = std::fs::metadata(dir.path().join("raft.redb"))?.len();
    let max_expected_bytes = 12 * 1024 * 1024;
    assert!(
        db_size_bytes < max_expected_bytes,
        "expected compacted raft.redb to stay below {max_expected_bytes} bytes, got {db_size_bytes} bytes"
    );
    Ok(())
}

#[test]
fn load_metadata_defers_blob_reads_and_on_demand_loaders_verify_blake3() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = super::RedbLogStore::open(dir.path())?;

    let snap_bytes = vec![0x5A; 256 * 1024];
    let seed_bytes = vec![0xA5; 128 * 1024];
    let seed_ref = crate::naming::content_ref_bytes(&seed_bytes);
    let snapshot = sample_snapshot(7, &snap_bytes);
    let hard_state = super::PersistedHardState {
        current_term: 2,
        commit_index: 7,
        last_applied: 7,
        seeded: true,
        ..super::PersistedHardState::default()
    };

    store.save_genesis_seed_parts(
        super::GenesisSeedParts {
            position: molten_raft_core::model::LogPosition { index: 7, term: 2 },
            application_state_ref: &seed_ref,
            bytes: &seed_bytes,
        },
        &hard_state,
    )?;
    store.persist_snapshot(&snapshot, &snap_bytes, super::LogSuffixRetention::TruncateSuffix, &hard_state)?;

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

    let reopened = super::RedbLogStore::open(dir.path())?;
    assert!(reopened.load_metadata()?.snapshot.is_some());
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
        let store = super::RedbLogStore::open(dir.path())?;
        store.save_hard_state(&expected_hard_state)?;
    }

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

    let read_only_probe =
        redb::Database::builder().set_cache_size(super::PROBE_REDB_CACHE_BYTES).open_read_only(&db_path);
    assert!(
        matches!(read_only_probe, Err(redb::DatabaseError::RepairAborted)),
        "expected open_read_only to return DatabaseError::RepairAborted on unclean shutdown"
    );

    assert!(super::RedbLogStore::has_persisted_state(dir.path())?);
    let recovered = super::RedbLogStore::open(dir.path())?;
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

    let probe_result = super::RedbLogStore::has_persisted_state(dir.path());
    assert!(
        matches!(probe_result, Err(crate::member::NodeError::Storage(_))),
        "expected has_persisted_state to fail closed on corrupt raft.redb"
    );
    Ok(())
}
