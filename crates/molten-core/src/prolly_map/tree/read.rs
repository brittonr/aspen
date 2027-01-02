use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

type OptionalKeyRange = Option<(Vec<u8>, Vec<u8>)>;
type WalkResult = Result<OptionalKeyRange, Vec<MerkleError>>;

// r[impl molten.prolly_map.canonical_nodes]
// r[impl molten.prolly_map.history_independence]
pub fn validate_snapshot(profile: &MerkleSpec, snapshot: &IndexSnapshot) -> Result<IndexReadResult, Vec<MerkleError>> {
    let mut cache = DecodedNodeMemo::operation_scoped(
        u32::try_from(snapshot.blocks.len()).map_err(|_| vec![MerkleError::GraphLimitExceeded])?,
    );
    validate_snapshot_cached(profile, snapshot, &mut cache)
}

/// Validate a snapshot, decoding through a decoded-node cache.
///
/// The structural walk covers every node of the snapshot exactly as the
/// uncached validation does. The cache only removes the decode of a block whose
/// identity and bytes match an already verified decode.
// r[impl molten.prolly.cache]
pub fn validate_snapshot_cached(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    cache: &mut DecodedNodeMemo,
) -> Result<IndexReadResult, Vec<MerkleError>> {
    let mut issues = validate_spec(profile);
    validate_root(profile, &snapshot.root, &mut issues);
    let blocks = block_index(&snapshot.blocks, &mut issues);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let mut state = WalkState::default();
    let mut walk = Walk {
        profile,
        blocks: &blocks,
        cache,
    };
    walk.node(&snapshot.root.top_node_ref, snapshot.root.height, &mut state)?;
    let unexpected = blocks
        .keys()
        .filter(|node_ref| !state.closure.contains(**node_ref))
        .map(|node_ref| MerkleError::UnexpectedBlock((*node_ref).to_string()))
        .collect::<Vec<_>>();
    if !unexpected.is_empty() {
        return Err(unexpected);
    }
    let entry_count = u32::try_from(state.entries.len()).map_err(|_| vec![MerkleError::EntryLimitExceeded])?;
    if entry_count != snapshot.root.entry_count {
        return Err(vec![MerkleError::RootEntryCountMismatch]);
    }
    let entry_issues = super::encoding::validate_entries(profile, &state.entries);
    if !entry_issues.is_empty() {
        return Err(entry_issues);
    }
    let visited_nodes = u32::try_from(state.closure.len()).map_err(|_| vec![MerkleError::GraphLimitExceeded])?;
    debug_assert_eq!(entry_count, snapshot.root.entry_count);
    debug_assert_eq!(state.closure.len(), blocks.len());
    Ok(IndexReadResult {
        root_ref: snapshot.root.root_ref.clone(),
        entries: state.entries,
        closure: state.closure.into_iter().map(PageRef::new).collect(),
        graph_facts: state.graph_facts,
        visited_nodes,
        leaf_spans: state.leaf_spans,
        work: state.work,
    })
}

pub fn point_lookup(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    key: &[u8],
) -> Result<Option<SemanticEntry>, Vec<MerkleError>> {
    let read = validate_snapshot(profile, snapshot)?;
    match read.entries.binary_search_by(|entry| entry.key.as_slice().cmp(key)) {
        Ok(index) => Ok(read.entries.get(index).cloned()),
        Err(_) => Ok(None),
    }
}

pub fn range_lookup(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    start: &[u8],
    end: &[u8],
) -> Result<IndexReadResult, Vec<MerkleError>> {
    if start > end {
        return Err(vec![MerkleError::ChildRangeInvalid]);
    }
    let mut read = validate_snapshot(profile, snapshot)?;
    read.entries.retain(|entry| entry.key.as_slice() >= start && entry.key.as_slice() <= end);
    Ok(read)
}

#[derive(Default)]
struct WalkState {
    entries: Vec<SemanticEntry>,
    closure: alloc::collections::BTreeSet<String>,
    active: alloc::collections::BTreeSet<String>,
    graph_facts: Vec<GraphFact>,
    leaf_spans: Vec<LeafSpan>,
    work: MerkleWorkCounters,
}

struct Walk<'a, 'c> {
    profile: &'a MerkleSpec,
    blocks: &'a alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
    cache: &'c mut DecodedNodeMemo,
}

impl Walk<'_, '_> {
    fn decode(&mut self, node_ref: &PageRef, state: &mut WalkState) -> Result<MerklePage, Vec<MerkleError>> {
        let block = self
            .blocks
            .get(node_ref.as_str())
            .ok_or_else(|| vec![MerkleError::MissingBlock(node_ref.as_str().to_string())])?;
        state.work.nodes_read = state.work.nodes_read.saturating_add(1);
        let (node, is_decoded) = decode_block_cached(self.profile, block, self.cache)?;
        if is_decoded {
            state.work.nodes_decoded = state.work.nodes_decoded.saturating_add(1);
        }
        Ok(node)
    }

    fn node(&mut self, node_ref: &PageRef, height: u16, state: &mut WalkState) -> WalkResult {
        if state.closure.contains(node_ref.as_str()) {
            return self.existing_range(node_ref, state);
        }
        if !state.active.insert(node_ref.as_str().to_string()) {
            return Err(vec![MerkleError::TreeCycle(node_ref.as_str().to_string())]);
        }
        let node = self.decode(node_ref, state)?;
        let result = match node {
            MerklePage::Leaf(leaf) => walk_leaf(leaf, height, state)?,
            MerklePage::Internal(internal) => self.internal(internal, height, state)?,
        };
        state.active.remove(node_ref.as_str());
        state.closure.insert(node_ref.as_str().to_string());
        Ok(result)
    }

    fn internal(&mut self, internal: InternalPage, height: u16, state: &mut WalkState) -> WalkResult {
        let child_height = height.checked_sub(1).ok_or_else(|| vec![MerkleError::TreeHeightExceeded])?;
        let node_ref = internal.node_ref.clone();
        let children = internal.children.iter().map(|child| child.node_ref.clone()).collect::<Vec<_>>();
        let mut actual_min = None;
        let mut actual_max = None;
        for child in internal.children {
            let range = self
                .node(&child.node_ref, child_height, state)?
                .ok_or_else(|| vec![MerkleError::ChildRangeInvalid])?;
            if range.0 != child.min_key || range.1 != child.max_key {
                return Err(vec![MerkleError::ChildRangeInvalid]);
            }
            if actual_min.is_none() {
                actual_min = Some(range.0);
            }
            actual_max = Some(range.1);
        }
        debug_assert!(!children.is_empty());
        debug_assert_eq!(child_height.saturating_add(1), height);
        state.graph_facts.push(GraphFact {
            node_ref,
            children,
            complete: true,
        });
        Ok(actual_min.zip(actual_max))
    }

    fn existing_range(&mut self, node_ref: &PageRef, state: &mut WalkState) -> WalkResult {
        match self.decode(node_ref, state)? {
            MerklePage::Leaf(leaf) => Ok(leaf
                .entries
                .first()
                .zip(leaf.entries.last())
                .map(|(first, last)| (first.key.clone(), last.key.clone()))),
            MerklePage::Internal(internal) => Ok(internal
                .children
                .first()
                .zip(internal.children.last())
                .map(|(first, last)| (first.min_key.clone(), last.max_key.clone()))),
        }
    }
}

fn walk_leaf(leaf: LeafPage, height: u16, state: &mut WalkState) -> WalkResult {
    if height != 0 {
        return Err(vec![MerkleError::TreeHeightExceeded]);
    }
    let range = leaf
        .entries
        .first()
        .zip(leaf.entries.last())
        .map(|(first, last)| (first.key.clone(), last.key.clone()));
    state.leaf_spans.push(LeafSpan {
        node_ref: leaf.node_ref.clone(),
        start: state.entries.len(),
        len: leaf.entries.len(),
    });
    state.graph_facts.push(GraphFact {
        node_ref: leaf.node_ref,
        children: Vec::new(),
        complete: true,
    });
    state.entries.extend(leaf.entries);
    debug_assert_eq!(height, 0);
    debug_assert_eq!(
        state.leaf_spans.last().map(|span| span.start.saturating_add(span.len)),
        Some(state.entries.len())
    );
    Ok(range)
}

fn validate_root(profile: &MerkleSpec, root: &MerkleRoot, issues: &mut Vec<MerkleError>) {
    if root.schema != PROLLY_ROOT_SCHEMA {
        issues.push(MerkleError::RootSchemaMismatch);
    }
    if root.profile_ref != profile.profile_ref {
        issues.push(MerkleError::RootProfileMismatch);
    }
    if root.height > profile.limits.max_tree_height {
        issues.push(MerkleError::TreeHeightExceeded);
    }
    if !is_content_ref(root.top_node_ref.as_str()) || !is_content_ref(root.root_ref.as_str()) {
        issues.push(MerkleError::MalformedReference(root.root_ref.as_str().to_string()));
    }
    match super::build::derive_root_ref(profile, &root.top_node_ref, root.height, root.entry_count) {
        Ok(expected) if expected != root.root_ref => issues.push(MerkleError::RootIdentityMismatch),
        Ok(_) => {}
        Err(issue) => issues.push(issue),
    }
}

fn block_index<'a>(
    blocks: &'a [EncodedBlock],
    issues: &mut Vec<MerkleError>,
) -> alloc::collections::BTreeMap<&'a str, &'a EncodedBlock> {
    let mut index = alloc::collections::BTreeMap::new();
    for block in blocks {
        index_block_entry(&mut index, block, issues);
    }
    index
}

fn index_block_entry<'a>(
    index: &mut alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
    block: &'a EncodedBlock,
    issues: &mut Vec<MerkleError>,
) {
    let node_ref = block.node_ref.as_str();
    if !is_content_ref(node_ref) {
        issues.push(MerkleError::MalformedReference(node_ref.to_string()));
    }
    if let Some(prior) = index.insert(node_ref, block) {
        issues.push(if prior.bytes == block.bytes {
            MerkleError::DuplicateBlock(node_ref.to_string())
        } else {
            MerkleError::BlockBytesMismatch(node_ref.to_string())
        });
    }
}
