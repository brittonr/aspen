use molten_core::prolly_map::*;

use super::super::*;

pub(super) const SHELL_ENTRY_COUNT: usize = 64;
pub(super) const SHELL_VALUE_BYTES: usize = 64;
pub(super) const UPDATE_INDEX: usize = SHELL_ENTRY_COUNT / 2;
pub(super) const MAP_ID: &str = "semantic-state";
pub(super) const INITIAL_GENERATION: u64 = 0;
pub(super) const FIRST_GENERATION: u64 = 1;
pub(super) const SECOND_GENERATION: u64 = 2;

#[cfg(feature = "marble-object-store")]
pub(super) struct TestWorkspace {
    dir: tempfile::TempDir,
}

#[cfg(feature = "marble-object-store")]
impl std::ops::Deref for TestWorkspace {
    type Target = std::path::Path;

    fn deref(&self) -> &Self::Target {
        self.dir.path()
    }
}

#[cfg(feature = "marble-object-store")]
impl AsRef<std::path::Path> for TestWorkspace {
    fn as_ref(&self) -> &std::path::Path {
        self.dir.path()
    }
}

#[cfg(feature = "marble-object-store")]
pub(super) fn temp_workspace(label: &str) -> TestWorkspace {
    let dir = tempfile::Builder::new()
        .prefix(&format!("molten-prolly-{label}-"))
        .tempdir()
        .expect("temporary prolly workspace");
    TestWorkspace { dir }
}

pub(super) fn profile() -> MerkleSpec {
    standard_merkle_spec().expect("profile")
}

pub(super) fn entries() -> Vec<SemanticEntry> {
    (0..SHELL_ENTRY_COUNT)
        .map(|index| SemanticEntry {
            key: format!("key-{index:04}").into_bytes(),
            value: vec![b'v'; SHELL_VALUE_BYTES],
        })
        .collect()
}

pub(super) fn initial_plan() -> EditPlan {
    let profile = profile();
    let empty = construct_index(&profile, &[]).expect("empty map");
    let edits = entries().into_iter().map(IndexEdit::Insert).collect::<Vec<_>>();
    plan_edits(&profile, &empty.snapshot, &edits).expect("initial plan")
}

pub(super) fn update_plan(snapshot: &IndexSnapshot) -> EditPlan {
    let item = entries().get(UPDATE_INDEX).cloned().expect("update entry");
    let updated = SemanticEntry {
        key: item.key,
        value: vec![b'z'; SHELL_VALUE_BYTES],
    };
    plan_edits(&profile(), snapshot, &[IndexEdit::Update(updated)]).expect("update plan")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(super) enum UnknownMode {
    None,
    BeforeApply,
    AfterApply,
    /// The first staging commit fails after possible durability.
    StagingCommitUnknown,
    /// The readback fails as if the stored head were corrupt.
    CorruptReadback,
}

pub(super) struct MemoryPort {
    pub(super) blocks: std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) head: Option<PublishedTreeRoot>,
    pub(super) unknown_mode: UnknownMode,
    pub(super) compare_calls: u32,
    pub(super) pins: std::collections::BTreeSet<String>,
    pub(super) retention_generation: u64,
    pub(super) staging_attempted: bool,
}

impl MemoryPort {
    pub(super) fn new(unknown_mode: UnknownMode) -> Self {
        Self {
            blocks: std::collections::BTreeMap::new(),
            head: None,
            unknown_mode,
            compare_calls: 0,
            pins: std::collections::BTreeSet::new(),
            retention_generation: 0,
            staging_attempted: false,
        }
    }

    fn current_inventory(&self) -> RetentionInventory {
        let mut roots = Vec::new();
        if let Some(head) = &self.head {
            roots.push(head.root.top_node_ref.clone());
        }
        roots.sort();
        roots.dedup();
        let pins = self.pins.iter().map(|pin| PageRef::new(pin.clone())).collect();
        RetentionInventory {
            roots,
            pins,
            retention_generation: self.retention_generation,
        }
    }
}

impl ProllyBlockStorePort for MemoryPort {
    fn read_block(&self, node_ref: &PageRef) -> StorageBoundaryResult<Option<Vec<u8>>> {
        Ok(self.blocks.get(node_ref.as_str()).cloned())
    }

    fn open_read_session(&self, bounds: ReadSessionBounds) -> StorageBoundaryResult<Box<dyn ProllyReadSession + '_>> {
        Ok(Box::new(MemorySession {
            blocks: &self.blocks,
            bounds,
            blocks_read: 0,
            bytes_copied: 0,
            is_closed: false,
        }))
    }

    fn stage_blocks(&mut self, blocks: &[EncodedBlock]) -> StorageBoundaryResult<()> {
        if self.unknown_mode == UnknownMode::StagingCommitUnknown && !self.staging_attempted {
            self.staging_attempted = true;
            return Err(StorageBoundaryError::new(
                "scripted-unknown",
                "staging commit failed after possible durability",
                crate::OutcomeCertainty::Unknown,
            ));
        }
        for block in blocks {
            self.blocks.insert(block.node_ref.as_str().to_string(), block.bytes.clone());
        }
        Ok(())
    }

    fn read_root(&self, _map_id: &str) -> StorageBoundaryResult<Option<PublishedTreeRoot>> {
        if self.unknown_mode == UnknownMode::CorruptReadback {
            return Err(StorageBoundaryError::new(
                "prolly-head-shape",
                "stored head has the wrong field count",
                crate::OutcomeCertainty::Definite,
            ));
        }
        Ok(self.head.clone())
    }

    fn compare_and_advance(
        &mut self,
        _map_id: &str,
        _expected: &ExpectedTreeRoot,
        next: &PublishedTreeRoot,
    ) -> StorageBoundaryResult<PublicationObservation> {
        self.compare_calls += 1;
        assert!(self.compare_calls > 0);
        assert!(!next.root.root_ref.as_str().is_empty());
        match self.unknown_mode {
            UnknownMode::BeforeApply => {
                Err(StorageBoundaryError::new("scripted-unknown", "before apply", crate::OutcomeCertainty::Unknown))
            }
            UnknownMode::AfterApply => {
                self.head = Some(next.clone());
                Err(StorageBoundaryError::new("scripted-unknown", "after apply", crate::OutcomeCertainty::Unknown))
            }
            UnknownMode::None => {
                self.head = Some(next.clone());
                Ok(PublicationObservation::Applied)
            }
            UnknownMode::StagingCommitUnknown => {
                self.head = Some(next.clone());
                Ok(PublicationObservation::Applied)
            }
            UnknownMode::CorruptReadback => {
                Err(StorageBoundaryError::new("scripted-unknown", "corrupt readback", crate::OutcomeCertainty::Unknown))
            }
        }
    }
}

impl ProllyRetentionPort for MemoryPort {
    fn pin_blocks(&mut self, node_refs: &[PageRef]) -> StorageBoundaryResult<()> {
        for node_ref in node_refs {
            self.pins.insert(node_ref.as_str().to_string());
        }
        Ok(())
    }

    fn release_pins(&mut self, node_refs: &[PageRef]) -> StorageBoundaryResult<()> {
        for node_ref in node_refs {
            self.pins.remove(node_ref.as_str());
        }
        Ok(())
    }

    fn retention_inventory(&self) -> StorageBoundaryResult<RetentionInventory> {
        Ok(self.current_inventory())
    }

    fn compare_retention_inventory_and_delete(
        &mut self,
        expected: &RetentionInventory,
        candidates: &[PageRef],
    ) -> StorageBoundaryResult<GcDeletionOutcome> {
        let current = self.current_inventory();
        if current.roots != expected.roots {
            return Ok(GcDeletionOutcome::InventoryMismatch {
                reason: "published-roots-changed",
            });
        }
        if current.retention_generation != expected.retention_generation {
            return Ok(GcDeletionOutcome::InventoryMismatch {
                reason: "retention-generation-changed",
            });
        }
        if !expected.pins.iter().all(|pin| current.pins.contains(pin)) {
            return Ok(GcDeletionOutcome::InventoryMismatch {
                reason: "expected-pin-missing",
            });
        }
        if candidates.iter().any(|candidate| current.pins.contains(candidate)) {
            return Ok(GcDeletionOutcome::InventoryMismatch {
                reason: "candidate-is-pinned",
            });
        }
        for node_ref in candidates {
            self.blocks.remove(node_ref.as_str());
        }
        assert_eq!(current.roots, expected.roots);
        assert_eq!(current.retention_generation, expected.retention_generation);
        Ok(GcDeletionOutcome::Deleted {
            deleted: candidates.to_vec(),
        })
    }
}

pub(super) struct MemorySession<'a> {
    blocks: &'a std::collections::BTreeMap<String, Vec<u8>>,
    bounds: ReadSessionBounds,
    blocks_read: u32,
    bytes_copied: u64,
    is_closed: bool,
}

impl ProllyReadSession for MemorySession<'_> {
    fn read_block(&mut self, node_ref: &PageRef) -> StorageBoundaryResult<Option<Vec<u8>>> {
        if self.is_closed {
            return Err(StorageBoundaryError::new(
                "prolly-read-session-closed",
                "the read session is closed",
                crate::OutcomeCertainty::Definite,
            ));
        }
        if self.blocks_read >= self.bounds.max_blocks {
            return Err(StorageBoundaryError::new(
                "prolly-read-session-block-bound",
                "the read session block bound is reached",
                crate::OutcomeCertainty::Definite,
            ));
        }
        let bytes = self.blocks.get(node_ref.as_str()).cloned();
        self.blocks_read += 1;
        self.bytes_copied += bytes.as_ref().map_or(0, |bytes| bytes.len() as u64);
        assert!(!self.is_closed);
        assert!(self.blocks_read <= self.bounds.max_blocks);
        Ok(bytes)
    }

    fn close(&mut self) -> ReadSessionObservation {
        self.is_closed = true;
        ReadSessionObservation {
            blocks_read: self.blocks_read,
            bytes_copied: self.bytes_copied,
            transactions_opened: 1,
            end: ReadSessionEnd::Closed,
        }
    }
}
