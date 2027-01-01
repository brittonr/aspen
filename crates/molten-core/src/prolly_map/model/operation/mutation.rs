use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum IndexEdit {
    Insert(SemanticEntry),
    Update(SemanticEntry),
    Delete(Vec<u8>),
}

/// Operation-level storage work counters.
///
/// The counters measure work an operation performed: blocks read, blocks
/// decoded, subtrees the operation did not traverse, read transactions opened,
/// and block bytes copied. They are behavioral facts, distinct from structural
/// sharing such as the count of node identities two snapshots share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MerkleWorkCounters {
    pub nodes_read: u32,
    pub nodes_decoded: u32,
    pub subtrees_not_traversed: u32,
    pub transactions_opened: u32,
    pub bytes_copied: u64,
}

impl MerkleWorkCounters {
    /// The counters of two operations combined.
    pub const fn combined(self, other: Self) -> Self {
        Self {
            nodes_read: self.nodes_read.saturating_add(other.nodes_read),
            nodes_decoded: self.nodes_decoded.saturating_add(other.nodes_decoded),
            subtrees_not_traversed: self.subtrees_not_traversed.saturating_add(other.subtrees_not_traversed),
            transactions_opened: self.transactions_opened.saturating_add(other.transactions_opened),
            bytes_copied: self.bytes_copied.saturating_add(other.bytes_copied),
        }
    }
}

/// How an edit plan built its next map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EditStrategy {
    /// Every block of the next map was rebuilt from the full entry sequence.
    FullRebuild,
    /// Only the affected leaf region was rechunked; the unchanged leaves were
    /// reused and the internal levels were rebuilt over the leaf ranges.
    Incremental,
    /// The incremental planner reached its work bound and completed through
    /// the full rebuild.
    RebuildFallback,
}

impl EditStrategy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FullRebuild => "full-rebuild",
            Self::Incremental => "incremental",
            Self::RebuildFallback => "rebuild-fallback",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPlan {
    pub profile_ref: SpecRef,
    pub prior_root_ref: RootRef,
    pub next: IndexBuild,
    pub staged_blocks: Vec<EncodedBlock>,
    pub reused_block_count: u32,
    pub edit_count: u32,
    /// How the plan built the next map.
    pub strategy: EditStrategy,
    /// The leaf blocks the plan encoded for the next map.
    pub leaves_encoded: u32,
    /// The work the plan performed, including the prior snapshot validation.
    pub work: MerkleWorkCounters,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DiffKind {
    Added,
    Removed,
    Modified,
}

impl DiffKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Modified => "modified",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRecord {
    pub kind: DiffKind,
    pub key: Vec<u8>,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDiff {
    pub left_root_ref: RootRef,
    pub right_root_ref: RootRef,
    pub records: Vec<DiffRecord>,
    /// The node identities both validated closures share. A structural fact:
    /// it says nothing about the work the comparison avoided.
    pub shared_node_count: u32,
    /// The work of validating both snapshots under the existing contracts.
    pub validation: MerkleWorkCounters,
    /// The work of the comparison after validation.
    pub comparison: MerkleWorkCounters,
    pub complete: bool,
    pub selects_merge_winner: bool,
}
