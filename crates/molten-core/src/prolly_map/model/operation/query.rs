use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexReadResult {
    pub root_ref: RootRef,
    pub entries: Vec<SemanticEntry>,
    pub closure: Vec<PageRef>,
    pub graph_facts: Vec<GraphFact>,
    pub visited_nodes: u32,
    /// The leaves of the snapshot in key order, as spans of `entries`.
    pub leaf_spans: Vec<LeafSpan>,
    /// The work the read performed.
    pub work: super::mutation::MerkleWorkCounters,
}

/// One leaf of a validated snapshot, as a span of its flattened entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafSpan {
    pub node_ref: PageRef,
    pub start: usize,
    pub len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphFact {
    pub node_ref: PageRef,
    pub children: Vec<PageRef>,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcPlan {
    pub profile_ref: SpecRef,
    pub roots: Vec<PageRef>,
    pub pins: Vec<PageRef>,
    pub reachable: Vec<PageRef>,
    pub candidate_unreachable: Vec<PageRef>,
    pub complete: bool,
    pub deletion_authorized: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifferentialDecision {
    Agreement,
    Divergence,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleDifferentialEvidence {
    pub map_root_ref: RootRef,
    pub oracle_observation_ref: String,
    pub decision: DifferentialDecision,
    pub first_divergence: Option<String>,
    pub cross_format_root_equality_required: bool,
    pub proves_correctness: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleBenchmarkResult {
    pub profile_ref: SpecRef,
    pub entry_count: u32,
    pub logical_bytes: u64,
    pub block_count: u32,
    pub block_bytes: u64,
    pub reused_blocks: u32,
    pub diff_records: u32,
    pub shared_node_count: u32,
    pub diff_subtrees_not_traversed: u32,
    pub diff_comparison_nodes_decoded: u32,
    pub gc_candidates: u32,
    pub restart_verified: bool,
    pub timing_proves_correctness: bool,
}

/// The bounds of one block read session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadSessionBounds {
    /// The most blocks the session may read.
    pub max_blocks: u32,
    /// The most block bytes the session may copy.
    pub max_bytes: u64,
}

/// How a read session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadSessionEnd {
    /// The caller closed the session.
    Closed,
    /// A request exceeded the session bounds, and the session refused it and
    /// every later request.
    BoundExhausted,
}

/// The closing observation of a read session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadSessionObservation {
    pub blocks_read: u32,
    pub bytes_copied: u64,
    pub transactions_opened: u32,
    pub end: ReadSessionEnd,
}
