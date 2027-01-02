use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One position of a demand-driven diff cursor.
enum DeltaItem {
    Node { node_ref: PageRef, height: u16 },
    Entry(SemanticEntry),
}

pub(super) struct DeltaComparison<'a, 'c> {
    pub(super) profile: &'a MerkleSpec,
    pub(super) left: alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
    pub(super) right: alloc::collections::BTreeMap<&'a str, &'a EncodedBlock>,
    pub(super) cache: &'c mut DecodedNodeMemo,
    pub(super) work: MerkleWorkCounters,
    pub(super) records: Vec<DiffRecord>,
}

impl DeltaComparison<'_, '_> {
    pub(super) fn run(&mut self, left: &IndexSnapshot, right: &IndexSnapshot) -> Result<(), Vec<MerkleError>> {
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
        debug_assert!(left_items.is_empty() && right_items.is_empty());
        debug_assert!(!length_exceeds(self.records.len(), self.profile.limits.max_diff_records));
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
        debug_assert!(self.work.nodes_read > 0);
        debug_assert!(self.work.nodes_decoded <= self.work.nodes_read);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum Side {
    Left,
    Right,
}
