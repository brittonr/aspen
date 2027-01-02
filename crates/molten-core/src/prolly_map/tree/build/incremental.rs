//! Incremental leaf planning over a prior validated build.

use super::super::encoding::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The bounds of the incremental leaf planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StagedEditBounds {
    /// The most entries the planner may rechunk before it falls back to the
    /// full rebuild.
    pub max_rechunked_entries: u32,
}

/// The prior leaf level the incremental planner reuses.
#[derive(Debug, Clone, Copy)]
pub struct StagedPrior<'a> {
    /// The flattened entries of the validated prior snapshot.
    pub entries: &'a [SemanticEntry],
    /// The prior leaves in key order, as spans of `entries`.
    pub leaf_spans: &'a [LeafSpan],
    /// The blocks of the prior snapshot.
    pub blocks: &'a [EncodedBlock],
}

/// The outcome of the incremental leaf planner.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum StagedConstructOutcome {
    /// The planner built the next map.
    Built {
        build: IndexBuild,
        leaves_encoded: u32,
        rechunked_entries: u32,
    },
    /// The planner reached its work bound, or the input has no reusable leaf
    /// level. The caller completes through the full rebuild.
    Fallback,
}

/// Build the next map by rechunking only the affected leaf region.
///
/// Leaf chunking restarts its size accumulator at every chunk start, so a
/// chunk that starts at a prior leaf start, with the same remaining entries,
/// produces the same chunks as the prior build from that point on. The planner
/// reuses the prior leaves before the first changed entry, rechunks from the
/// start of the leaf that holds it, and resumes reusing prior leaves as soon
/// as a new chunk ends at a prior leaf start inside the unchanged suffix. The
/// internal levels and the root are then built over the complete leaf level
/// exactly as the full rebuild builds them, so the canonical root is the same.
// r[impl molten.prolly.incremental]
pub fn construct_index_staged(
    profile: &MerkleSpec,
    prior: StagedPrior<'_>,
    next_entries: &[SemanticEntry],
    bounds: StagedEditBounds,
) -> Result<StagedConstructOutcome, Vec<MerkleError>> {
    validate_staged(profile, next_entries)?;
    let Some(plan) = RechunkPlan::new(prior, next_entries) else {
        return Ok(StagedConstructOutcome::Fallback);
    };
    let Some(rechunk) = rechunk_leaves(profile, prior, next_entries, bounds, &plan)? else {
        return Ok(StagedConstructOutcome::Fallback);
    };
    let build = finish_construct(profile, next_entries, rechunk.level, rechunk.blocks)?;
    Ok(StagedConstructOutcome::Built {
        build,
        leaves_encoded: rechunk.leaves_encoded,
        rechunked_entries: rechunk.rechunked_entries,
    })
}

fn validate_staged(profile: &MerkleSpec, next_entries: &[SemanticEntry]) -> Result<(), Vec<MerkleError>> {
    let mut issues = validate_spec(profile);
    issues.extend(validate_entries(profile, next_entries));
    if length_exceeds(next_entries.len(), profile.limits.max_entries) {
        issues.push(MerkleError::EntryLimitExceeded);
    }
    issues.sort();
    issues.dedup();
    if issues.is_empty() {
        return Ok(());
    }
    Err(issues)
}

/// The unchanged prefix, suffix and prior leaf index the rechunk loop reuses.
struct RechunkPlan<'a> {
    start: usize,
    aligned_from: usize,
    first_leaf: usize,
    prior_starts: alloc::collections::BTreeMap<usize, usize>,
    block_index: alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
}

impl<'a> RechunkPlan<'a> {
    fn new(prior: StagedPrior<'a>, next_entries: &[SemanticEntry]) -> Option<Self> {
        if prior.entries.is_empty() || next_entries.is_empty() || prior.leaf_spans.is_empty() {
            return None;
        }
        let prior_len = prior.entries.len();
        let next_len = next_entries.len();
        let prefix = prior.entries.iter().zip(next_entries).take_while(|(left, right)| left == right).count();
        let max_suffix = prior_len.min(next_len).saturating_sub(prefix);
        let suffix = prior
            .entries
            .iter()
            .rev()
            .zip(next_entries.iter().rev())
            .take(max_suffix)
            .take_while(|(left, right)| left == right)
            .count();
        let anchor = prefix.min(prior_len.saturating_sub(1));
        let first_leaf = prior.leaf_spans.iter().rposition(|span| span.start <= anchor).unwrap_or(0);
        let start = prior.leaf_spans[first_leaf].start;
        let aligned_from = next_len.saturating_sub(suffix);
        let prior_starts = prior.leaf_spans.iter().enumerate().map(|(index, span)| (span.start, index)).collect();
        let block_index = prior.blocks.iter().map(|block| (block.node_ref.as_str(), block)).collect();
        debug_assert!(first_leaf < prior.leaf_spans.len());
        debug_assert!(start <= next_len);
        Some(Self {
            start,
            aligned_from,
            first_leaf,
            prior_starts,
            block_index,
        })
    }
}

struct Rechunk {
    level: Vec<LevelNode>,
    blocks: alloc::collections::BTreeMap<String, EncodedBlock>,
    leaves_encoded: u32,
    rechunked_entries: u32,
}

fn rechunk_leaves(
    profile: &MerkleSpec,
    prior: StagedPrior<'_>,
    next_entries: &[SemanticEntry],
    bounds: StagedEditBounds,
    plan: &RechunkPlan<'_>,
) -> Result<Option<Rechunk>, Vec<MerkleError>> {
    let prior_len = prior.entries.len();
    let next_len = next_entries.len();
    let mut level = Vec::with_capacity(prior.leaf_spans.len().saturating_add(1));
    let mut blocks = alloc::collections::BTreeMap::<String, EncodedBlock>::new();
    for span in &prior.leaf_spans[..plan.first_leaf] {
        level.push(reused_leaf_node(prior, &plan.block_index, span, &mut blocks)?);
    }
    let mut current = Vec::new();
    let mut leaves_encoded = 0_u32;
    let mut rechunked_entries = 0_u32;
    let mut resume_from = None;
    for (position, entry) in next_entries.iter().enumerate().skip(plan.start) {
        if current.is_empty() && position > plan.start && position >= plan.aligned_from {
            let prior_position = position.saturating_add(prior_len).saturating_sub(next_len);
            if let Some(&leaf_index) = plan.prior_starts.get(&prior_position) {
                resume_from = Some(leaf_index);
                break;
            }
        }
        if rechunked_entries >= bounds.max_rechunked_entries {
            return Ok(None);
        }
        rechunked_entries = rechunked_entries.saturating_add(1);
        let mut candidate = current.clone();
        candidate.push(entry.clone());
        let candidate_bytes = leaf_encoded_len(profile, &candidate).map_err(|issue| vec![issue])?;
        if !current.is_empty() && candidate_bytes > profile.max_node_bytes {
            level.push(new_leaf_node(profile, core::mem::take(&mut current), &mut blocks)?);
            leaves_encoded = leaves_encoded.saturating_add(1);
            candidate = vec![entry.clone()];
            let single_bytes = leaf_encoded_len(profile, &candidate).map_err(|issue| vec![issue])?;
            if single_bytes > profile.max_node_bytes {
                return Err(vec![MerkleError::NodeSizeLimitExceeded]);
            }
        }
        current = candidate;
        let current_bytes = leaf_encoded_len(profile, &current).map_err(|issue| vec![issue])?;
        if boundary_decision(profile, &entry.key, current_bytes).map_err(|issue| vec![issue])? {
            level.push(new_leaf_node(profile, core::mem::take(&mut current), &mut blocks)?);
            leaves_encoded = leaves_encoded.saturating_add(1);
        }
    }
    if !current.is_empty() {
        level.push(new_leaf_node(profile, current, &mut blocks)?);
        leaves_encoded = leaves_encoded.saturating_add(1);
    }
    if let Some(leaf_index) = resume_from {
        for span in &prior.leaf_spans[leaf_index..] {
            level.push(reused_leaf_node(prior, &plan.block_index, span, &mut blocks)?);
        }
    }
    debug_assert!(!level.is_empty());
    debug_assert!(rechunked_entries <= bounds.max_rechunked_entries);
    Ok(Some(Rechunk {
        level,
        blocks,
        leaves_encoded,
        rechunked_entries,
    }))
}

fn new_leaf_node(
    profile: &MerkleSpec,
    chunk: Vec<SemanticEntry>,
    blocks: &mut alloc::collections::BTreeMap<String, EncodedBlock>,
) -> Result<LevelNode, Vec<MerkleError>> {
    let block = encode_leaf(profile, &chunk)?;
    let range = range_for_entries(&chunk, &block)?;
    blocks.insert(block.node_ref.as_str().to_string(), block.clone());
    Ok(LevelNode { range, block })
}

fn reused_leaf_node(
    prior: StagedPrior<'_>,
    block_index: &alloc::collections::BTreeMap<&str, &EncodedBlock>,
    span: &LeafSpan,
    blocks: &mut alloc::collections::BTreeMap<String, EncodedBlock>,
) -> Result<LevelNode, Vec<MerkleError>> {
    let block = *block_index
        .get(span.node_ref.as_str())
        .ok_or_else(|| vec![MerkleError::MissingBlock(span.node_ref.as_str().to_string())])?;
    let end = span.start.checked_add(span.len).ok_or_else(|| vec![MerkleError::EntryLimitExceeded])?;
    let chunk = prior
        .entries
        .get(span.start..end)
        .ok_or_else(|| vec![MerkleError::MissingBlock(span.node_ref.as_str().to_string())])?;
    let range = range_for_entries(chunk, block)?;
    blocks.insert(block.node_ref.as_str().to_string(), block.clone());
    Ok(LevelNode {
        range,
        block: block.clone(),
    })
}
