use super::super::*;
use super::encoding::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod incremental;
mod rebalance;

pub use incremental::*;

const BOUNDARY_SCALE: u64 = 1_024;
const TARGET_BOUNDARY_THRESHOLD: u64 = 128;
const BOUNDARY_SCORE_BYTES: usize = core::mem::size_of::<u64>();

struct LevelNode {
    range: ChildRange,
    block: EncodedBlock,
}

// r[impl molten.prolly_map.history_independence]
// r[impl molten.prolly_map.boundaries]
pub fn construct_index(profile: &MerkleSpec, entries: &[SemanticEntry]) -> Result<IndexBuild, Vec<MerkleError>> {
    let mut issues = validate_spec(profile);
    issues.extend(validate_entries(profile, entries));
    if length_exceeds(entries.len(), profile.limits.max_entries) {
        issues.push(MerkleError::EntryLimitExceeded);
    }
    issues.sort();
    issues.dedup();
    if !issues.is_empty() {
        return Err(issues);
    }

    let leaf_chunks = chunk_entries(profile, entries).map_err(|issue| vec![issue])?;
    let mut level = Vec::with_capacity(leaf_chunks.len());
    for chunk in leaf_chunks {
        let block = encode_leaf(profile, &chunk)?;
        let range = range_for_entries(&chunk, &block)?;
        level.push(LevelNode { range, block });
    }
    let blocks = level
        .iter()
        .map(|node| (node.block.node_ref.as_str().to_string(), node.block.clone()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    debug_assert!(!level.is_empty());
    debug_assert_eq!(level.len(), blocks.len());
    finish_construct(profile, entries, level, blocks)
}

/// Build the internal levels and the root over a complete leaf level.
///
/// The full rebuild and the incremental planner both finish here, so the
/// internal levels and the root follow one construction.
fn finish_construct(
    profile: &MerkleSpec,
    entries: &[SemanticEntry],
    leaves: Vec<LevelNode>,
    mut blocks: alloc::collections::BTreeMap<String, EncodedBlock>,
) -> Result<IndexBuild, Vec<MerkleError>> {
    let mut level = leaves;
    let mut height = 0_u16;
    while level.len() > 1 {
        height = height.checked_add(1).ok_or_else(|| vec![MerkleError::TreeHeightExceeded])?;
        if height > profile.limits.max_tree_height {
            return Err(vec![MerkleError::TreeHeightExceeded]);
        }
        level = construct_internal_level(profile, level, &mut blocks)?;
    }
    let top = level.first().ok_or_else(|| vec![MerkleError::MissingBlock("empty-build".to_string())])?;
    let entry_count = u32::try_from(entries.len()).map_err(|_| vec![MerkleError::EntryLimitExceeded])?;
    let root = MerkleRoot {
        schema: PROLLY_ROOT_SCHEMA.to_string(),
        profile_ref: profile.profile_ref.clone(),
        top_node_ref: top.block.node_ref.clone(),
        height,
        entry_count,
        root_ref: derive_root_ref(profile, &top.block.node_ref, height, entry_count).map_err(|issue| vec![issue])?,
    };
    let blocks = blocks.into_values().collect::<Vec<_>>();
    let logical_bytes = logical_bytes(entries).map_err(|issue| vec![issue])?;
    let block_bytes = blocks
        .iter()
        .try_fold(0_u64, |total, block| {
            let block_len_bytes = u64::try_from(block.bytes.len()).map_err(|_| MerkleError::NodeSizeLimitExceeded)?;
            total.checked_add(block_len_bytes).ok_or(MerkleError::NodeSizeLimitExceeded)
        })
        .map_err(|issue| vec![issue])?;
    debug_assert_eq!(level.len(), 1);
    debug_assert!(height <= profile.limits.max_tree_height);
    Ok(IndexBuild {
        snapshot: IndexSnapshot { root, blocks },
        logical_bytes,
        block_bytes,
    })
}

pub fn derive_root_ref(
    profile: &MerkleSpec,
    top_node_ref: &PageRef,
    height: u16,
    entry_count: u32,
) -> Result<RootRef, MerkleError> {
    let mut hasher = hasher(&profile.root_domain)?;
    hasher.update_tagged_str(b"profile-ref", profile.profile_ref.as_str()).map_err(identity_issue)?;
    hasher.update_tagged_str(b"top-node-ref", top_node_ref.as_str()).map_err(identity_issue)?;
    hasher.update_tagged_u64_le(b"height", u64::from(height));
    hasher.update_tagged_u64_le(b"entry-count", u64::from(entry_count));
    Ok(RootRef::new(format!("blake3:{}", hasher.finish().to_hex())))
}

pub fn boundary_decision(profile: &MerkleSpec, key: &[u8], encoded_bytes: u32) -> Result<bool, MerkleError> {
    if encoded_bytes >= profile.max_node_bytes {
        return Ok(true);
    }
    if encoded_bytes < profile.min_node_bytes {
        return Ok(false);
    }
    let threshold = boundary_threshold(profile, encoded_bytes)?;
    let mut hasher = hasher(&profile.boundary_domain)?;
    hasher.update_tagged_str(b"seed-ref", &profile.boundary_seed_ref).map_err(identity_issue)?;
    hasher.update_tagged_bytes(b"key", key).map_err(identity_issue)?;
    hasher.update_tagged_u64_le(b"encoded-size", u64::from(encoded_bytes));
    let digest = hasher.finish();
    let score_bytes = digest
        .as_bytes()
        .get(..BOUNDARY_SCORE_BYTES)
        .ok_or(MerkleError::IdentityFailure("boundary digest is too short".to_string()))?;
    let score_array = <[u8; BOUNDARY_SCORE_BYTES]>::try_from(score_bytes)
        .map_err(|_| MerkleError::IdentityFailure("boundary score width mismatch".to_string()))?;
    let score = u64::from_le_bytes(score_array) % BOUNDARY_SCALE;
    debug_assert!(encoded_bytes >= profile.min_node_bytes && encoded_bytes < profile.max_node_bytes);
    debug_assert!(score < BOUNDARY_SCALE);
    Ok(score < threshold)
}

fn chunk_entries(profile: &MerkleSpec, entries: &[SemanticEntry]) -> Result<Vec<Vec<SemanticEntry>>, MerkleError> {
    if entries.is_empty() {
        return Ok(vec![Vec::new()]);
    }
    let mut chunks = Vec::with_capacity(entries.len());
    let mut current = Vec::new();
    for entry in entries {
        let mut candidate = current.clone();
        candidate.push(entry.clone());
        let candidate_bytes = leaf_encoded_len(profile, &candidate)?;
        if !current.is_empty() && candidate_bytes > profile.max_node_bytes {
            chunks.push(core::mem::take(&mut current));
            candidate = vec![entry.clone()];
            let single_bytes = leaf_encoded_len(profile, &candidate)?;
            if single_bytes > profile.max_node_bytes {
                return Err(MerkleError::NodeSizeLimitExceeded);
            }
        }
        current = candidate;
        let current_bytes = leaf_encoded_len(profile, &current)?;
        if boundary_decision(profile, &entry.key, current_bytes)? {
            chunks.push(core::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    debug_assert!(!chunks.is_empty());
    debug_assert_eq!(chunks.iter().map(Vec::len).sum::<usize>(), entries.len());
    Ok(chunks)
}

fn construct_internal_level(
    profile: &MerkleSpec,
    prior: Vec<LevelNode>,
    blocks: &mut alloc::collections::BTreeMap<String, EncodedBlock>,
) -> Result<Vec<LevelNode>, Vec<MerkleError>> {
    let ranges = prior.into_iter().map(|node| node.range).collect::<Vec<_>>();
    let groups = chunk_children(profile, ranges).map_err(|issue| vec![issue])?;
    let mut next = Vec::with_capacity(groups.len());
    for group in groups {
        next.push(encode_internal_level_node(profile, &group, blocks)?);
    }
    Ok(next)
}

fn encode_internal_level_node(
    profile: &MerkleSpec,
    group: &[ChildRange],
    blocks: &mut alloc::collections::BTreeMap<String, EncodedBlock>,
) -> Result<LevelNode, Vec<MerkleError>> {
    let block = encode_internal(profile, group)?;
    let range = range_for_children(group, &block)?;
    blocks.insert(block.node_ref.as_str().to_string(), block.clone());
    Ok(LevelNode { range, block })
}

fn chunk_children(profile: &MerkleSpec, children: Vec<ChildRange>) -> Result<Vec<Vec<ChildRange>>, MerkleError> {
    let mut groups = Vec::with_capacity(children.len());
    let mut current = Vec::new();
    for child in children {
        let mut candidate = current.clone();
        candidate.push(child.clone());
        let candidate_bytes = internal_encoded_len(profile, &candidate)?;
        let is_over_fanout = candidate.len() > usize::from(profile.max_fanout);
        if !current.is_empty() && (candidate_bytes > profile.max_node_bytes || is_over_fanout) {
            groups.push(core::mem::take(&mut current));
            candidate = vec![child.clone()];
        }
        current = candidate;
        let current_bytes = internal_encoded_len(profile, &current)?;
        let has_minimum = current.len() >= usize::from(profile.min_fanout);
        if has_minimum && boundary_decision(profile, &child.max_key, current_bytes)? {
            groups.push(core::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    let balanced = rebalance::compact_last_group(profile, groups)?.groups;
    debug_assert!(!balanced.is_empty());
    debug_assert!(balanced.iter().all(|group| !group.is_empty()));
    Ok(balanced)
}

fn range_for_entries(entries: &[SemanticEntry], block: &EncodedBlock) -> Result<ChildRange, Vec<MerkleError>> {
    if entries.is_empty() {
        return Ok(ChildRange {
            min_key: Vec::new(),
            max_key: Vec::new(),
            node_ref: block.node_ref.clone(),
            encoded_len: block_len(block)?,
        });
    }
    Ok(ChildRange {
        min_key: entries.first().ok_or_else(|| vec![MerkleError::EmptyKey])?.key.clone(),
        max_key: entries.last().ok_or_else(|| vec![MerkleError::EmptyKey])?.key.clone(),
        node_ref: block.node_ref.clone(),
        encoded_len: block_len(block)?,
    })
}

fn range_for_children(children: &[ChildRange], block: &EncodedBlock) -> Result<ChildRange, Vec<MerkleError>> {
    Ok(ChildRange {
        min_key: children.first().ok_or_else(|| vec![MerkleError::EmptyInternalNode])?.min_key.clone(),
        max_key: children.last().ok_or_else(|| vec![MerkleError::EmptyInternalNode])?.max_key.clone(),
        node_ref: block.node_ref.clone(),
        encoded_len: block_len(block)?,
    })
}

fn block_len(block: &EncodedBlock) -> Result<u32, Vec<MerkleError>> {
    u32::try_from(block.bytes.len()).map_err(|_| vec![MerkleError::NodeSizeLimitExceeded])
}

fn logical_bytes(entries: &[SemanticEntry]) -> Result<u64, MerkleError> {
    entries.iter().try_fold(0_u64, |total, entry| {
        let key = u64::try_from(entry.key.len()).map_err(|_| MerkleError::EntryLimitExceeded)?;
        let value = u64::try_from(entry.value.len()).map_err(|_| MerkleError::EntryLimitExceeded)?;
        total
            .checked_add(key)
            .and_then(|total| total.checked_add(value))
            .ok_or(MerkleError::EntryLimitExceeded)
    })
}

fn boundary_threshold(profile: &MerkleSpec, encoded_bytes: u32) -> Result<u64, MerkleError> {
    if encoded_bytes < profile.target_node_bytes {
        let progress = u64::from(encoded_bytes.saturating_sub(profile.min_node_bytes));
        let span = u64::from(profile.target_node_bytes.saturating_sub(profile.min_node_bytes));
        return progress
            .checked_mul(TARGET_BOUNDARY_THRESHOLD)
            .and_then(|value| value.checked_div(span))
            .ok_or(MerkleError::ProfileBoundInvalid("boundary-span"));
    }
    let progress = u64::from(encoded_bytes.saturating_sub(profile.target_node_bytes));
    let span = u64::from(profile.max_node_bytes.saturating_sub(profile.target_node_bytes));
    let remaining = BOUNDARY_SCALE - TARGET_BOUNDARY_THRESHOLD;
    let growth = progress
        .checked_mul(remaining)
        .and_then(|value| value.checked_div(span))
        .ok_or(MerkleError::ProfileBoundInvalid("boundary-span"))?;
    debug_assert!(encoded_bytes >= profile.target_node_bytes);
    debug_assert!(span > 0);
    TARGET_BOUNDARY_THRESHOLD
        .checked_add(growth)
        .map(|threshold| threshold.min(BOUNDARY_SCALE))
        .ok_or(MerkleError::ProfileBoundInvalid("boundary-threshold"))
}

fn length_exceeds(count: usize, maximum: u32) -> bool {
    match u32::try_from(count) {
        Ok(value) => value > maximum,
        Err(_) => true,
    }
}
