//! Clean-room Willow/Meadowcap 3D range-based set reconciliation (`#![no_std]` + `alloc`).
//!
//! Indexes live assertions along the canonical coordinate `(namespace, origin_node, facet_id,
//! value_ref)`, summarizes arbitrary key ranges with domain-separated BLAKE3 fingerprints, and
//! bisects differing ranges in `O(log N)` rounds until leaf deltas transfer in `O(k)`.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::faults::*;
use super::filter::*;
use super::machine::*;
use super::model::*;
use super::tenure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Maximum leaf assertions transferred directly without further range bisection.
pub const MAX_RECONCILE_LEAF_ITEMS: usize = 8;
/// Hard bound on bisection recursion/round depth.
pub const MAX_RECONCILE_DEPTH: usize = 32;

const RANGE_FINGERPRINT_DOMAIN: &str = "molten.federated_dataspace.range_fingerprint.v1";

/// Canonical 3D+value coordinate ordering live assertions for range-based set reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReconcileKey {
    pub namespace: String,
    pub origin_node: String,
    pub facet_id: String,
    pub value_ref: String,
}

impl ReconcileKey {
    pub fn from_assertion(assertion: &FederatedAssertion) -> Self {
        Self {
            namespace: value_record_label(&assertion.value).unwrap_or("").to_owned(),
            origin_node: assertion.origin_node.clone(),
            facet_id: assertion.facet_id.clone(),
            value_ref: assertion.value.value_ref().to_owned(),
        }
    }
}

/// One endpoint of a canonical reconciliation key range.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RangeBound {
    Unbounded,
    Included(ReconcileKey),
    Excluded(ReconcileKey),
}

/// Half-open or closed canonical key range `[start, end]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeBounds {
    pub start: RangeBound,
    pub end: RangeBound,
}

impl RangeBounds {
    pub const fn full() -> Self {
        Self {
            start: RangeBound::Unbounded,
            end: RangeBound::Unbounded,
        }
    }

    pub fn contains(&self, key: &ReconcileKey) -> bool {
        let is_ge_start = match &self.start {
            RangeBound::Unbounded => true,
            RangeBound::Included(bound) => key >= bound,
            RangeBound::Excluded(bound) => key > bound,
        };
        let is_le_end = match &self.end {
            RangeBound::Unbounded => true,
            RangeBound::Included(bound) => key <= bound,
            RangeBound::Excluded(bound) => key < bound,
        };
        is_ge_start && is_le_end
    }
}

/// Fingerprint summary for all assertions falling inside `bounds`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeSummary {
    pub bounds: RangeBounds,
    pub count: usize,
    pub fingerprint: String,
}

/// Deterministic action emitted when comparing a remote peer's [`RangeSummary`] against local
/// state.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RangeDiffAction {
    InSync,
    Split {
        left: RangeSummary,
        right: RangeSummary,
    },
    TransferItems {
        bounds: RangeBounds,
        assertions: Vec<FederatedAssertion>,
        tombstones: Vec<RevocationTombstone>,
        facet_fences: Vec<((String, String), FacetSessionFence)>,
        peer_retracted_epochs: Vec<(String, u64)>,
    },
}

/// Deterministic report from running bounded two-peer range reconciliation to convergence.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PairReconcileReport {
    pub rounds: usize,
    pub split_count: usize,
    pub transfers_a_to_b: usize,
    pub transfers_b_to_a: usize,
    pub converged: bool,
}

impl FederatedState {
    /// Computes the deterministic BLAKE3 fingerprint summary of all live assertions in `bounds`.
    pub fn range_summary(&self, bounds: &RangeBounds) -> RangeSummary {
        let entries = self.sorted_entries_in_range(bounds);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(entries.len() as u64).to_le_bytes());
        for (coord, assertion) in &entries {
            append_len_str(&mut bytes, &coord.namespace);
            append_len_str(&mut bytes, &coord.origin_node);
            append_len_str(&mut bytes, &coord.facet_id);
            append_len_str(&mut bytes, &coord.value_ref);
            bytes.extend_from_slice(&assertion.lease_epoch.to_le_bytes());
            bytes.extend_from_slice(&assertion.lease_expires_tick.to_le_bytes());
            append_len_str(&mut bytes, assertion.capability_id.as_deref().unwrap_or(""));
        }
        RangeSummary {
            bounds: bounds.clone(),
            count: entries.len(),
            fingerprint: molten_preserves_core::identity::domain_ref(RANGE_FINGERPRINT_DOMAIN, &bytes).into_string(),
        }
    }

    /// Compares a remote peer's [`RangeSummary`] against local state and returns either
    /// `InSync`, a midpoint `Split` into two disjoint sub-ranges, or `TransferItems` at leaves.
    pub fn reconcile_range_probe(&self, remote: &RangeSummary, depth: u32) -> Result<RangeDiffAction, FederatedError> {
        let Ok(depth_usize) = usize::try_from(depth) else {
            return Err(FederatedError::ReconcileDepthExceeded {
                max_depth: MAX_RECONCILE_DEPTH,
            });
        };
        if depth_usize > MAX_RECONCILE_DEPTH {
            return Err(FederatedError::ReconcileDepthExceeded {
                max_depth: MAX_RECONCILE_DEPTH,
            });
        }
        let local = self.range_summary(&remote.bounds);
        if local.count == remote.count && local.fingerprint == remote.fingerprint {
            return Ok(RangeDiffAction::InSync);
        }
        let entries = self.sorted_entries_in_range(&remote.bounds);
        if entries.len() <= MAX_RECONCILE_LEAF_ITEMS
            || remote.count <= MAX_RECONCILE_LEAF_ITEMS
            || depth_usize == MAX_RECONCILE_DEPTH
        {
            return Ok(RangeDiffAction::TransferItems {
                bounds: remote.bounds.clone(),
                assertions: entries.into_iter().map(|(_, a)| a.clone()).collect(),
                tombstones: self.tombstones.values().cloned().collect(),
                facet_fences: self.facet_sessions.iter().map(|(k, v)| (k.clone(), *v)).collect(),
                peer_retracted_epochs: self.peer_retracted_through_epoch.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            });
        }
        let mid = entries.len() / 2;
        let pivot = entries[mid].0.clone();
        let left_bounds = RangeBounds {
            start: remote.bounds.start.clone(),
            end: RangeBound::Excluded(pivot.clone()),
        };
        let right_bounds = RangeBounds {
            start: RangeBound::Included(pivot),
            end: remote.bounds.end.clone(),
        };
        debug_assert!(depth_usize < MAX_RECONCILE_DEPTH);
        debug_assert!(mid > 0);
        Ok(RangeDiffAction::Split {
            left: self.range_summary(&left_bounds),
            right: self.range_summary(&right_bounds),
        })
    }

    fn sorted_entries_in_range(&self, bounds: &RangeBounds) -> Vec<(ReconcileKey, &FederatedAssertion)> {
        let mut indexed: alloc::collections::BTreeMap<ReconcileKey, &FederatedAssertion> =
            alloc::collections::BTreeMap::new();
        for assertion in self.assertions.values() {
            let coord = ReconcileKey::from_assertion(assertion);
            if bounds.contains(&coord) {
                if indexed.len() >= super::MAX_FEDERATED_ASSERTIONS {
                    break;
                }
                indexed.insert(coord, assertion);
            }
        }
        indexed.into_iter().collect()
    }
}

/// Runs bounded range-based set reconciliation between two replicas until convergence.
pub fn reconcile_pair_deterministic(
    left: &mut FederatedState,
    right: &mut FederatedState,
) -> Result<PairReconcileReport, FederatedError> {
    let mut report = PairReconcileReport::default();
    let left_d = left.anti_entropy_digest("left");
    let right_d = right.anti_entropy_digest("right");
    if left_d.tombstones_fingerprint != right_d.tombstones_fingerprint
        || left_d.fences_fingerprint != right_d.fences_fingerprint
    {
        sync_metadata_only(left, right)?;
        sync_metadata_only(right, left)?;
    }
    let mut queue: Vec<(RangeBounds, u32)> = vec![(RangeBounds::full(), 0)];
    while let Some((bounds, depth)) = queue.pop() {
        report.rounds = report.rounds.saturating_add(1);
        let left_summary = left.range_summary(&bounds);
        match right.reconcile_range_probe(&left_summary, depth)? {
            RangeDiffAction::InSync => {}
            RangeDiffAction::Split { left: l, right: r } => {
                report.split_count = report.split_count.saturating_add(1);
                queue.push((r.bounds, depth.saturating_add(1)));
                queue.push((l.bounds, depth.saturating_add(1)));
            }
            RangeDiffAction::TransferItems {
                bounds: leaf_bounds,
                assertions: right_items,
                tombstones: right_tombs,
                facet_fences: right_fences,
                peer_retracted_epochs: right_peer_fences,
            } => {
                let left_items: Vec<FederatedAssertion> = left
                    .assertions()
                    .values()
                    .filter(|a| leaf_bounds.contains(&ReconcileKey::from_assertion(a)))
                    .cloned()
                    .collect();
                let left_tombs: Vec<RevocationTombstone> = left.tombstones().values().cloned().collect();
                let left_fences: Vec<((String, String), FacetSessionFence)> =
                    left.facet_sessions.iter().map(|(k, v)| (k.clone(), *v)).collect();
                let left_peer_fences: Vec<(String, u64)> =
                    left.peer_retracted_through_epoch.iter().map(|(k, v)| (k.clone(), *v)).collect();
                report.transfers_b_to_a = report.transfers_b_to_a.saturating_add(right_items.len());
                report.transfers_a_to_b = report.transfers_a_to_b.saturating_add(left_items.len());
                left.apply_anti_entropy_delta(right_tombs, right_fences, right_peer_fences, right_items)?;
                right.apply_anti_entropy_delta(left_tombs, left_fences, left_peer_fences, left_items)?;
            }
        }
    }
    let final_left = left.anti_entropy_digest("left");
    let final_right = right.anti_entropy_digest("right");
    report.converged = final_left.root_fingerprint == final_right.root_fingerprint
        && final_left.tombstones_fingerprint == final_right.tombstones_fingerprint
        && final_left.fences_fingerprint == final_right.fences_fingerprint;
    debug_assert!(report.rounds > 0);
    debug_assert!(queue.is_empty());
    Ok(report)
}

fn sync_metadata_only(source: &FederatedState, target: &mut FederatedState) -> Result<(), FederatedError> {
    let tombs = source.tombstones.values().cloned().collect();
    let fences = source.facet_sessions.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let peer_fences = source.peer_retracted_through_epoch.iter().map(|(k, v)| (k.clone(), *v)).collect();
    target.apply_anti_entropy_delta(tombs, fences, peer_fences, Vec::new())?;
    Ok(())
}

pub(super) fn append_len_str<B: Extend<u8>>(buf: &mut B, text: &str) {
    let text_len = super::filter::usize_to_u64(text.len());
    buf.extend(text_len.to_le_bytes());
    buf.extend(text.as_bytes().iter().copied());
}
