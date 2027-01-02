// The retention boundary of the local Prolly block store.
//
// The pins, the retention generation, and the compare-and-delete operation
// live apart from the block and head operations: the deletion boundary
// compares the current durable inventory and deletes in one write transaction,
// so a stale admission cannot remove content that became reachable or pinned.

use molten_core::prolly_map::*;
use redb::ReadableDatabase;
use redb::ReadableTable;

use super::store::*;
use super::*;

impl ProllyRetentionPort for LocalTreeBlockBackend {
    fn pin_blocks(&mut self, node_refs: &[PageRef]) -> StorageBoundaryResult<()> {
        let write = self
            .database
            .begin_write()
            .map_err(|error| redb_error(MerklePortPhase::Staging, MerklePortFailureKind::Write, error))?;
        {
            let mut pins = write
                .open_table(PROLLY_PINS_TABLE)
                .map_err(|error| redb_error(MerklePortPhase::Staging, MerklePortFailureKind::Write, error))?;
            for node_ref in node_refs {
                pins.insert(node_ref.as_str(), b"".as_slice())
                    .map_err(|error| redb_error(MerklePortPhase::Staging, MerklePortFailureKind::Write, error))?;
            }
        }
        write
            .commit()
            .map_err(|error| redb_error(MerklePortPhase::Staging, MerklePortFailureKind::Commit, error))
    }

    fn release_pins(&mut self, node_refs: &[PageRef]) -> StorageBoundaryResult<()> {
        let write = self
            .database
            .begin_write()
            .map_err(|error| redb_error(MerklePortPhase::Publication, MerklePortFailureKind::Write, error))?;
        {
            let mut pins = write
                .open_table(PROLLY_PINS_TABLE)
                .map_err(|error| redb_error(MerklePortPhase::Publication, MerklePortFailureKind::Write, error))?;
            for node_ref in node_refs {
                pins.remove(node_ref.as_str())
                    .map_err(|error| redb_error(MerklePortPhase::Publication, MerklePortFailureKind::Write, error))?;
            }
        }
        write
            .commit()
            .map_err(|error| redb_error(MerklePortPhase::Publication, MerklePortFailureKind::Commit, error))
    }

    fn retention_inventory(&self) -> StorageBoundaryResult<RetentionInventory> {
        let read = self
            .database
            .begin_read()
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?;
        let heads = read
            .open_table(PROLLY_HEADS_TABLE)
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?;
        let mut roots = Vec::with_capacity(MAX_HEADS);
        for head in heads
            .iter()
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?
        {
            let (_key, value) =
                head.map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?;
            let head = decode_head(value.value()).map_err(|error| {
                StorageBoundaryError::new(error.code, error.detail, crate::OutcomeCertainty::Definite)
            })?;
            roots.push(head.root.top_node_ref);
        }
        roots.sort();
        roots.dedup();
        let pins = read
            .open_table(PROLLY_PINS_TABLE)
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?;
        let mut pinned = Vec::with_capacity(MAX_PINS);
        for pin in pins
            .iter()
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?
        {
            let (key, _value) =
                pin.map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?;
            pinned.push(node_ref_from_key(key.value()));
        }
        pinned.sort();
        pinned.dedup();
        let meta = read
            .open_table(PROLLY_META_TABLE)
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?;
        let retention_generation = meta
            .get(PROLLY_RETENTION_GENERATION_KEY)
            .map_err(|error| redb_error(MerklePortPhase::Readback, MerklePortFailureKind::Read, error))?
            .map(|value| value.value())
            .unwrap_or(0);
        debug_assert!(roots.windows(2).all(|pair| pair[0] < pair[1]));
        debug_assert!(pinned.windows(2).all(|pair| pair[0] < pair[1]));
        Ok(RetentionInventory {
            roots,
            pins: pinned,
            retention_generation,
        })
    }

    fn compare_retention_inventory_and_delete(
        &mut self,
        expected: &RetentionInventory,
        candidates: &[PageRef],
    ) -> StorageBoundaryResult<GcDeletionOutcome> {
        let write = self
            .database
            .begin_write()
            .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Write, error))?;
        if let Some(mismatch) = verify_write_retention_inventory(&write, expected, candidates)? {
            return Ok(mismatch);
        }
        let mut removed = 0_usize;
        {
            let mut blocks = write
                .open_table(PROLLY_BLOCKS_TABLE)
                .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Write, error))?;
            for node_ref in candidates {
                blocks
                    .remove(node_ref.as_str())
                    .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Write, error))?;
                removed = removed.saturating_add(1);
            }
        }
        write
            .commit()
            .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Commit, error))?;
        debug_assert_eq!(removed, candidates.len());
        debug_assert!(expected.roots.windows(2).all(|pair| pair[0] <= pair[1]));
        Ok(GcDeletionOutcome::Deleted {
            deleted: candidates.to_vec(),
        })
    }
}

fn verify_write_retention_inventory(
    write: &redb::WriteTransaction,
    expected: &RetentionInventory,
    candidates: &[PageRef],
) -> StorageBoundaryResult<Option<GcDeletionOutcome>> {
    let heads = write
        .open_table(PROLLY_HEADS_TABLE)
        .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?;
    let mut roots = Vec::with_capacity(MAX_HEADS);
    for head in heads
        .iter()
        .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?
    {
        let (_key, value) =
            head.map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?;
        let head = decode_head(value.value())
            .map_err(|error| StorageBoundaryError::new(error.code, error.detail, crate::OutcomeCertainty::Definite))?;
        roots.push(head.root.top_node_ref);
    }
    roots.sort();
    roots.dedup();
    if roots != expected.roots {
        return Ok(Some(GcDeletionOutcome::InventoryMismatch {
            reason: "published-roots-changed",
        }));
    }
    let meta = write
        .open_table(PROLLY_META_TABLE)
        .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?;
    let retention_generation = meta
        .get(PROLLY_RETENTION_GENERATION_KEY)
        .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?
        .map(|value| value.value())
        .unwrap_or(0);
    if retention_generation != expected.retention_generation {
        return Ok(Some(GcDeletionOutcome::InventoryMismatch {
            reason: "retention-generation-changed",
        }));
    }
    let pins = write
        .open_table(PROLLY_PINS_TABLE)
        .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?;
    let mut pinned = Vec::with_capacity(MAX_PINS);
    for pin in pins
        .iter()
        .map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?
    {
        let (key, _value) =
            pin.map_err(|error| redb_error(MerklePortPhase::Deletion, MerklePortFailureKind::Read, error))?;
        pinned.push(node_ref_from_key(key.value()));
    }
    pinned.sort();
    pinned.dedup();
    if !expected.pins.iter().all(|pin| pinned.contains(pin)) {
        return Ok(Some(GcDeletionOutcome::InventoryMismatch {
            reason: "expected-pin-missing",
        }));
    }
    if candidates.iter().any(|candidate| pinned.contains(candidate)) {
        return Ok(Some(GcDeletionOutcome::InventoryMismatch {
            reason: "candidate-is-pinned",
        }));
    }
    debug_assert_eq!(roots, expected.roots);
    debug_assert_eq!(retention_generation, expected.retention_generation);
    Ok(None)
}

fn node_ref_from_key(key: &str) -> PageRef {
    PageRef::new(key.to_string())
}
