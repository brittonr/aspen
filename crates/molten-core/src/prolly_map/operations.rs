#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod diff;

pub use diff::*;

use super::*;

/// The default bound on the entries one incremental edit may rechunk.
pub const DEFAULT_MAX_RECHUNKED_ENTRIES: u32 = 1_024;

/// Plan one atomic batch of edits.
///
/// The plan rechunks only the affected leaf region and reuses the rest, under
/// the default work bound, and falls back to the full rebuild when the bound is
/// reached. The canonical root is the one the full rebuild produces.
// r[impl molten.prolly_map.history_independence]
pub fn plan_edits(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    edits: &[IndexEdit],
) -> Result<EditPlan, Vec<MerkleError>> {
    plan_edits_with_bounds(profile, snapshot, edits, StagedEditBounds {
        max_rechunked_entries: DEFAULT_MAX_RECHUNKED_ENTRIES,
    })
}

/// Plan one atomic batch of edits under an explicit incremental work bound.
// r[impl molten.prolly.incremental]
pub fn plan_edits_with_bounds(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    edits: &[IndexEdit],
    bounds: StagedEditBounds,
) -> Result<EditPlan, Vec<MerkleError>> {
    if length_exceeds(edits.len(), profile.limits.max_entries) {
        return Err(vec![MerkleError::EditCountExceeded]);
    }
    let prior = validate_snapshot(profile, snapshot)?;
    let canonical = edited_entries(&prior.entries, edits)?;
    let incremental = construct_index_staged(
        profile,
        StagedPrior {
            entries: &prior.entries,
            leaf_spans: &prior.leaf_spans,
            blocks: &snapshot.blocks,
        },
        &canonical,
        bounds,
    )?;
    let (next, strategy, leaves_encoded) = match incremental {
        StagedConstructOutcome::Built {
            build, leaves_encoded, ..
        } => (build, EditStrategy::Incremental, leaves_encoded),
        StagedConstructOutcome::Fallback => {
            let build = construct_index(profile, &canonical)?;
            let leaves = leaf_count(profile, &build)?;
            (build, EditStrategy::RebuildFallback, leaves)
        }
    };
    debug_assert!(!length_exceeds(edits.len(), profile.limits.max_entries));
    debug_assert_eq!(next.snapshot.root.profile_ref, profile.profile_ref);
    edit_plan(EditPlanInput {
        profile,
        snapshot,
        prior: &prior,
        edits,
        next,
        strategy,
        leaves_encoded,
    })
}

/// The rebuild-first reference planner, retained as the oracle.
///
/// It applies the edits to the full entry sequence and rebuilds every block.
pub fn plan_edits_reference(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    edits: &[IndexEdit],
) -> Result<EditPlan, Vec<MerkleError>> {
    if length_exceeds(edits.len(), profile.limits.max_entries) {
        return Err(vec![MerkleError::EditCountExceeded]);
    }
    let prior = validate_snapshot(profile, snapshot)?;
    let canonical = edited_entries(&prior.entries, edits)?;
    let next = construct_index(profile, &canonical)?;
    let leaves = leaf_count(profile, &next)?;
    debug_assert!(!length_exceeds(edits.len(), profile.limits.max_entries));
    debug_assert_eq!(next.snapshot.root.profile_ref, profile.profile_ref);
    edit_plan(EditPlanInput {
        profile,
        snapshot,
        prior: &prior,
        edits,
        next,
        strategy: EditStrategy::FullRebuild,
        leaves_encoded: leaves,
    })
}

fn edited_entries(prior: &[SemanticEntry], edits: &[IndexEdit]) -> Result<Vec<SemanticEntry>, Vec<MerkleError>> {
    let mut entries = prior
        .iter()
        .map(|entry| (entry.key.clone(), entry.value.clone()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    for edit in edits {
        apply_edit(&mut entries, edit)?;
    }
    Ok(entries.into_iter().map(|(key, value)| SemanticEntry { key, value }).collect())
}

fn leaf_count(profile: &MerkleSpec, build: &IndexBuild) -> Result<u32, Vec<MerkleError>> {
    let read = validate_snapshot(profile, &build.snapshot)?;
    count_u32(read.leaf_spans.len())
}

struct EditPlanInput<'a> {
    profile: &'a MerkleSpec,
    snapshot: &'a IndexSnapshot,
    prior: &'a IndexReadResult,
    edits: &'a [IndexEdit],
    next: IndexBuild,
    strategy: EditStrategy,
    leaves_encoded: u32,
}

fn edit_plan(input: EditPlanInput<'_>) -> Result<EditPlan, Vec<MerkleError>> {
    let EditPlanInput {
        profile,
        snapshot,
        prior,
        edits,
        next,
        strategy,
        leaves_encoded,
    } = input;
    let prior_refs = prior.closure.iter().map(PageRef::as_str).collect::<alloc::collections::BTreeSet<_>>();
    let next_refs = next
        .snapshot
        .blocks
        .iter()
        .map(|block| block.node_ref.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    let reused_block_count = u32::try_from(prior_refs.intersection(&next_refs).count())
        .map_err(|_| vec![MerkleError::GraphLimitExceeded])?;
    let staged_blocks = next
        .snapshot
        .blocks
        .iter()
        .filter(|block| !prior_refs.contains(block.node_ref.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let edit_count = u32::try_from(edits.len()).map_err(|_| vec![MerkleError::EditCountExceeded])?;
    debug_assert!(staged_blocks.len() <= next.snapshot.blocks.len());
    debug_assert_eq!(usize::try_from(edit_count).ok(), Some(edits.len()));
    Ok(EditPlan {
        profile_ref: profile.profile_ref.clone(),
        prior_root_ref: snapshot.root.root_ref.clone(),
        next,
        staged_blocks,
        reused_block_count,
        edit_count,
        strategy,
        leaves_encoded,
        work: prior.work,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RestartVerification {
    Unverified,
    Verified,
}

pub fn benchmark_index(
    build: &IndexBuild,
    edit: &EditPlan,
    diff: &IndexDiff,
    gc: &GcPlan,
    restart: RestartVerification,
) -> Result<MerkleBenchmarkResult, Vec<MerkleError>> {
    let is_restart_verified = match restart {
        RestartVerification::Unverified => false,
        RestartVerification::Verified => true,
    };
    if !diff.complete || diff.selects_merge_winner {
        return Err(vec![MerkleError::BenchmarkOverclaim]);
    }
    if gc.deletion_authorized || !is_restart_verified {
        return Err(vec![MerkleError::BenchmarkOverclaim]);
    }
    debug_assert!(diff.complete && !diff.selects_merge_winner);
    debug_assert!(!gc.deletion_authorized && is_restart_verified);
    Ok(MerkleBenchmarkResult {
        profile_ref: build.snapshot.root.profile_ref.clone(),
        entry_count: build.snapshot.root.entry_count,
        logical_bytes: build.logical_bytes,
        block_count: count_u32(build.snapshot.blocks.len())?,
        block_bytes: build.block_bytes,
        reused_blocks: edit.reused_block_count,
        diff_records: count_u32(diff.records.len())?,
        shared_node_count: diff.shared_node_count,
        diff_subtrees_not_traversed: diff.comparison.subtrees_not_traversed,
        diff_comparison_nodes_decoded: diff.comparison.nodes_decoded,
        gc_candidates: count_u32(gc.candidate_unreachable.len())?,
        restart_verified: is_restart_verified,
        timing_proves_correctness: false,
    })
}

fn apply_edit(
    entries: &mut alloc::collections::BTreeMap<Vec<u8>, Vec<u8>>,
    edit: &IndexEdit,
) -> Result<(), Vec<MerkleError>> {
    match edit {
        IndexEdit::Insert(entry) => {
            if entries.contains_key(&entry.key) {
                return Err(vec![MerkleError::EditInsertExisting(entry.key.clone())]);
            }
            entries.insert(entry.key.clone(), entry.value.clone());
        }
        IndexEdit::Update(entry) => {
            let Some(value) = entries.get_mut(&entry.key) else {
                return Err(vec![MerkleError::EditUpdateMissing(entry.key.clone())]);
            };
            *value = entry.value.clone();
        }
        IndexEdit::Delete(key) => {
            if entries.remove(key).is_none() {
                return Err(vec![MerkleError::EditDeleteMissing(key.clone())]);
            }
        }
    }
    debug_assert!(matches!(edit, IndexEdit::Delete(_)) || !entries.is_empty());
    debug_assert!(match edit {
        IndexEdit::Insert(entry) | IndexEdit::Update(entry) => entries.contains_key(&entry.key),
        IndexEdit::Delete(key) => !entries.contains_key(key),
    });
    Ok(())
}

fn added(entry: &SemanticEntry) -> DiffRecord {
    DiffRecord {
        kind: DiffKind::Added,
        key: entry.key.clone(),
        before: None,
        after: Some(entry.value.clone()),
    }
}

fn removed(entry: &SemanticEntry) -> DiffRecord {
    DiffRecord {
        kind: DiffKind::Removed,
        key: entry.key.clone(),
        before: Some(entry.value.clone()),
        after: None,
    }
}

fn modified(left: &SemanticEntry, right: &SemanticEntry) -> DiffRecord {
    DiffRecord {
        kind: DiffKind::Modified,
        key: left.key.clone(),
        before: Some(left.value.clone()),
        after: Some(right.value.clone()),
    }
}

fn count_u32(count: usize) -> Result<u32, Vec<MerkleError>> {
    u32::try_from(count).map_err(|_| vec![MerkleError::GraphLimitExceeded])
}

fn length_exceeds(count: usize, maximum: u32) -> bool {
    match u32::try_from(count) {
        Ok(value) => value > maximum,
        Err(_) => true,
    }
}
