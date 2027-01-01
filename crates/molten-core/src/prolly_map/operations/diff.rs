//! Snapshot diff traversal over validated snapshots.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Diff two validated snapshots, skipping equal subtrees and reusing one
/// operation-scoped decoded-node cache to produce the exact reference diff.
// r[impl molten.prolly_map.diff]
// r[impl molten.prolly.diff]
// r[impl molten.prolly.metrics]
pub fn delta_maps(
    profile: &MerkleSpec,
    left: &IndexSnapshot,
    right: &IndexSnapshot,
) -> Result<IndexDiff, Vec<MerkleError>> {
    let mut cache = DecodedNodeMemo::operation_scoped(
        u32::try_from(left.blocks.len().saturating_add(right.blocks.len()))
            .map_err(|_| vec![MerkleError::GraphLimitExceeded])?,
    );
    let left_read = validate_snapshot_cached(profile, left, &mut cache)?;
    let right_read = validate_snapshot_cached(profile, right, &mut cache)?;
    let shared_node_count = shared_nodes(&left_read, &right_read)?;
    let validation = left_read.work.combined(right_read.work);
    let mut comparison = DeltaComparison {
        profile,
        left: block_table(left),
        right: block_table(right),
        cache: &mut cache,
        work: MerkleWorkCounters::default(),
        records: Vec::new(),
    };
    comparison.run(left, right)?;
    let work = comparison.work;
    let records = comparison.records;
    Ok(IndexDiff {
        left_root_ref: left.root.root_ref.clone(),
        right_root_ref: right.root.root_ref.clone(),
        records,
        shared_node_count,
        validation,
        comparison: work,
        complete: true,
        selects_merge_winner: false,
    })
}

/// The flattened-merge reference diff, retained as the oracle.
///
/// It validates both snapshots and merges their complete entry sequences.
pub fn delta_maps_reference(
    profile: &MerkleSpec,
    left: &IndexSnapshot,
    right: &IndexSnapshot,
) -> Result<IndexDiff, Vec<MerkleError>> {
    let left_read = validate_snapshot(profile, left)?;
    let right_read = validate_snapshot(profile, right)?;
    let shared_node_count = shared_nodes(&left_read, &right_read)?;
    let validation = left_read.work.combined(right_read.work);
    let comparison = MerkleWorkCounters {
        nodes_read: left_read.visited_nodes.saturating_add(right_read.visited_nodes),
        ..MerkleWorkCounters::default()
    };
    if left.root.root_ref == right.root.root_ref {
        return Ok(IndexDiff {
            left_root_ref: left.root.root_ref.clone(),
            right_root_ref: right.root.root_ref.clone(),
            records: Vec::new(),
            shared_node_count,
            validation,
            comparison,
            complete: true,
            selects_merge_winner: false,
        });
    }
    let records = merge_sorted_entries(&left_read.entries, &right_read.entries, profile.limits.max_diff_records)?;
    Ok(IndexDiff {
        left_root_ref: left.root.root_ref.clone(),
        right_root_ref: right.root.root_ref.clone(),
        records,
        shared_node_count,
        validation,
        comparison,
        complete: true,
        selects_merge_winner: false,
    })
}

fn merge_sorted_entries(
    left_entries: &[SemanticEntry],
    right_entries: &[SemanticEntry],
    max_diff_records: u32,
) -> Result<Vec<DiffRecord>, Vec<MerkleError>> {
    let max_records = left_entries.len().saturating_add(right_entries.len());
    let initial_records = usize::try_from(max_diff_records).map_or(max_records, |bound| bound.min(max_records));
    let mut records = Vec::with_capacity(initial_records);
    let mut left_index = 0_usize;
    let mut right_index = 0_usize;
    while left_index < left_entries.len() || right_index < right_entries.len() {
        match (left_entries.get(left_index), right_entries.get(right_index)) {
            (Some(left_entry), Some(right_entry)) => match left_entry.key.cmp(&right_entry.key) {
                core::cmp::Ordering::Less => {
                    records.push(removed(left_entry));
                    left_index = left_index.saturating_add(1);
                }
                core::cmp::Ordering::Greater => {
                    records.push(added(right_entry));
                    right_index = right_index.saturating_add(1);
                }
                core::cmp::Ordering::Equal => {
                    if left_entry.value != right_entry.value {
                        records.push(modified(left_entry, right_entry));
                    }
                    left_index = left_index.saturating_add(1);
                    right_index = right_index.saturating_add(1);
                }
            },
            (Some(left_entry), None) => {
                records.push(removed(left_entry));
                left_index = left_index.saturating_add(1);
            }
            (None, Some(right_entry)) => {
                records.push(added(right_entry));
                right_index = right_index.saturating_add(1);
            }
            (None, None) => break,
        }
        if length_exceeds(records.len(), max_diff_records) {
            return Err(vec![MerkleError::DiffLimitExceeded]);
        }
    }
    Ok(records)
}

fn shared_nodes(left: &IndexReadResult, right: &IndexReadResult) -> Result<u32, Vec<MerkleError>> {
    let left_closure = left.closure.iter().map(PageRef::as_str).collect::<alloc::collections::BTreeSet<_>>();
    let right_closure = right.closure.iter().map(PageRef::as_str).collect::<alloc::collections::BTreeSet<_>>();
    u32::try_from(left_closure.intersection(&right_closure).count()).map_err(|_| vec![MerkleError::GraphLimitExceeded])
}

fn block_table(snapshot: &IndexSnapshot) -> alloc::collections::BTreeMap<&str, &EncodedBlock> {
    snapshot.blocks.iter().map(|block| (block.node_ref.as_str(), block)).collect()
}

/// One position of a demand-driven diff cursor.
enum DeltaItem {
    Node { node_ref: PageRef, height: u16 },
    Entry(SemanticEntry),
}

struct DeltaComparison<'a, 'c> {
    profile: &'a MerkleSpec,
    left: alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
    right: alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
    cache: &'c mut DecodedNodeMemo,
    work: MerkleWorkCounters,
    records: Vec<DiffRecord>,
}

impl DeltaComparison<'_, '_> {
    fn run(&mut self, left: &IndexSnapshot, right: &IndexSnapshot) -> Result<(), Vec<MerkleError>> {
        let mut left_items = alloc::collections::VecDeque::from([DeltaItem::Node {
            node_ref: left.root.top_node_ref.clone(),
            height: left.root.height,
        }]);
        let mut right_items = alloc::collections::VecDeque::from([DeltaItem::Node {
            node_ref: right.root.top_node_ref.clone(),
            height: right.root.height,
        }]);
        loop {
            match (left_items.front(), right_items.front()) {
                (None, None) => break,
                (
                    Some(DeltaItem::Node {
                        node_ref: left_ref,
                        height: left_height,
                    }),
                    Some(DeltaItem::Node {
                        node_ref: right_ref,
                        height: right_height,
                    }),
                ) => {
                    if left_ref == right_ref {
                        left_items.pop_front();
                        right_items.pop_front();
                        self.work.subtrees_not_traversed = self.work.subtrees_not_traversed.saturating_add(1);
                        continue;
                    }
                    let should_expand_left = left_height >= right_height;
                    let should_expand_right = right_height >= left_height;
                    if should_expand_left {
                        self.expand(Side::Left, &mut left_items)?;
                    }
                    if should_expand_right {
                        self.expand(Side::Right, &mut right_items)?;
                    }
                }
                (Some(DeltaItem::Node { .. }), _) => self.expand(Side::Left, &mut left_items)?,
                (_, Some(DeltaItem::Node { .. })) => self.expand(Side::Right, &mut right_items)?,
                (Some(DeltaItem::Entry(_)), _) | (_, Some(DeltaItem::Entry(_))) => {
                    self.consume_front_entries(&mut left_items, &mut right_items);
                }
            }
            if length_exceeds(self.records.len(), self.profile.limits.max_diff_records) {
                return Err(vec![MerkleError::DiffLimitExceeded]);
            }
        }
        Ok(())
    }

    fn consume_front_entries(
        &mut self,
        left_items: &mut alloc::collections::VecDeque<DeltaItem>,
        right_items: &mut alloc::collections::VecDeque<DeltaItem>,
    ) {
        match (left_items.front(), right_items.front()) {
            (Some(DeltaItem::Entry(left_entry)), Some(DeltaItem::Entry(right_entry))) => {
                match left_entry.key.cmp(&right_entry.key) {
                    core::cmp::Ordering::Less => {
                        self.records.push(removed(left_entry));
                        left_items.pop_front();
                    }
                    core::cmp::Ordering::Greater => {
                        self.records.push(added(right_entry));
                        right_items.pop_front();
                    }
                    core::cmp::Ordering::Equal => {
                        if left_entry.value != right_entry.value {
                            self.records.push(modified(left_entry, right_entry));
                        }
                        left_items.pop_front();
                        right_items.pop_front();
                    }
                }
            }
            (Some(DeltaItem::Entry(left_entry)), None) => {
                self.records.push(removed(left_entry));
                left_items.pop_front();
            }
            (None, Some(DeltaItem::Entry(right_entry))) => {
                self.records.push(added(right_entry));
                right_items.pop_front();
            }
            _ => {}
        }
    }

    fn expand(
        &mut self,
        side: Side,
        items: &mut alloc::collections::VecDeque<DeltaItem>,
    ) -> Result<(), Vec<MerkleError>> {
        let Some(DeltaItem::Node { node_ref, height }) = items.pop_front() else {
            return Ok(());
        };
        let blocks = match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        };
        let block = *blocks
            .get(node_ref.as_str())
            .ok_or_else(|| vec![MerkleError::MissingBlock(node_ref.as_str().to_string())])?;
        self.work.nodes_read = self.work.nodes_read.saturating_add(1);
        let (node, is_decoded) = decode_block_cached(self.profile, block, self.cache)?;
        if is_decoded {
            self.work.nodes_decoded = self.work.nodes_decoded.saturating_add(1);
        }
        match node {
            MerklePage::Leaf(leaf) => {
                for entry in leaf.entries.into_iter().rev() {
                    items.push_front(DeltaItem::Entry(entry));
                }
            }
            MerklePage::Internal(internal) => {
                let child_height = height.checked_sub(1).ok_or_else(|| vec![MerkleError::TreeHeightExceeded])?;
                for child in internal.children.into_iter().rev() {
                    items.push_front(DeltaItem::Node {
                        node_ref: child.node_ref,
                        height: child_height,
                    });
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum Side {
    Left,
    Right,
}
