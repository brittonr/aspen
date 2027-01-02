use super::*;

/// Pure, deterministic state machine for multi-peer BLAKE3 chunk pull/push coordination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPlanTracker {
    pub(super) direction: TransferDirection,
    pub(super) config: TransferPlanConfig,
    pub(super) expected: std::collections::BTreeMap<String, u64>,
    pub(super) already_present: std::collections::BTreeSet<String>,
    pub(super) pending_assignments: std::collections::BTreeMap<String, String>,
    pub(super) peer_sources: std::collections::BTreeMap<String, Vec<String>>,
    pub(super) failed_sources: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    pub(super) committed: std::collections::BTreeSet<String>,
    pub(super) rejections: Vec<TransferRejection>,
}

impl TransferPlanTracker {
    /// Plan a deterministic multi-peer transfer batch, deduplicating `already_present_refs` and
    /// balancing missing chunks across candidate peers in `peer_inventories`.
    pub fn plan(
        direction: TransferDirection,
        config: TransferPlanConfig,
        desired: &[ChunkDescriptor],
        already_present_refs: &std::collections::BTreeSet<String>,
        peer_inventories: &[PeerChunkInventory],
    ) -> crate::failures::Result<Self> {
        config.validate()?;
        if desired.len() > config.max_chunks_per_batch {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "transfer batch chunk count {} exceeds bound {}",
                desired.len(),
                config.max_chunks_per_batch
            )));
        }
        if peer_inventories.len() > config.max_peers {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "transfer batch peer count {} exceeds bound {}",
                peer_inventories.len(),
                config.max_peers
            )));
        }

        let expected = collect_expected_chunks(desired, config.max_chunk_bytes)?;
        let peer_map = collect_peer_map(peer_inventories)?;

        let mut already_present = std::collections::BTreeSet::new();
        let mut pending_assignments = std::collections::BTreeMap::new();
        let mut peer_sources: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
        let mut peer_load: std::collections::BTreeMap<String, usize> =
            peer_map.keys().map(|id| (id.clone(), 0)).collect();

        for chunk_ref in expected.keys() {
            if already_present_refs.contains(chunk_ref) {
                already_present.insert(chunk_ref.clone());
                continue;
            }
            let candidates = candidate_peers(&peer_map, direction, chunk_ref);
            if let Some(chosen) = candidates
                .iter()
                .min_by_key(|peer_id| match peer_load.get(*peer_id) {
                    Some(&count) => (0u8, count, *peer_id),
                    None => (1u8, 0usize, *peer_id),
                })
                .cloned()
            {
                if let Some(load) = peer_load.get_mut(&chosen) {
                    *load = load.saturating_add(1);
                }
                if pending_assignments.len() >= config.max_chunks_per_batch {
                    return Err(crate::failures::Failure::invalid_harness("pending_assignments exceeded batch bound"));
                }
                pending_assignments.insert(chunk_ref.clone(), chosen);
            }
            if peer_sources.len() >= config.max_chunks_per_batch {
                return Err(crate::failures::Failure::invalid_harness("peer_sources exceeded batch bound"));
            }
            peer_sources.insert(chunk_ref.clone(), candidates);
        }

        debug_assert!(expected.len() <= config.max_chunks_per_batch);
        debug_assert!(pending_assignments.len() <= expected.len());
        Ok(Self {
            direction,
            config,
            expected,
            already_present,
            pending_assignments,
            peer_sources,
            failed_sources: std::collections::BTreeMap::new(),
            committed: std::collections::BTreeSet::new(),
            rejections: Vec::new(),
        })
    }

    /// Direction of this transfer plan.
    #[must_use]
    pub const fn direction(&self) -> TransferDirection {
        self.direction
    }

    /// Configuration bounds governing this transfer plan.
    #[must_use]
    pub const fn config(&self) -> TransferPlanConfig {
        self.config
    }

    /// Planned `(chunk_ref -> assigned_peer_id)` map for missing chunks.
    #[must_use]
    pub fn pending_assignments(&self) -> &std::collections::BTreeMap<String, String> {
        &self.pending_assignments
    }

    /// Chunks deduplicated as already present prior to transfer.
    #[must_use]
    pub fn already_present(&self) -> &std::collections::BTreeSet<String> {
        &self.already_present
    }

    /// Chunks verified and committed during this transfer run.
    #[must_use]
    pub fn committed(&self) -> &std::collections::BTreeSet<String> {
        &self.committed
    }

    /// All rejected chunk events observed during this transfer run.
    #[must_use]
    pub fn rejections(&self) -> &[TransferRejection] {
        &self.rejections
    }

    /// Declared expected byte length for `chunk_ref`, if expected in this batch.
    #[must_use]
    pub fn expected_len(&self, chunk_ref: &str) -> Option<u64> {
        self.expected.get(chunk_ref).copied()
    }

    /// Return all expected chunks that are neither already present nor committed.
    #[must_use]
    pub fn missing_chunks(&self) -> Vec<String> {
        self.expected
            .keys()
            .filter(|chunk_ref| !self.already_present.contains(*chunk_ref) && !self.committed.contains(*chunk_ref))
            .cloned()
            .collect()
    }

    /// Whether every expected chunk is either deduplicated (`already_present`) or committed.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.expected
            .keys()
            .all(|chunk_ref| self.already_present.contains(chunk_ref) || self.committed.contains(chunk_ref))
    }
}

fn collect_expected_chunks(
    desired: &[ChunkDescriptor],
    max_chunk_bytes: usize,
) -> crate::failures::Result<std::collections::BTreeMap<String, u64>> {
    let max_bytes_u64 = u64::try_from(max_chunk_bytes)
        .map_err(|_| crate::failures::Failure::invalid_harness("max_chunk_bytes does not fit u64"))?;
    let mut expected = std::collections::BTreeMap::new();
    for desc in desired {
        let _digest = crate::blocks::validate_blob_ref(&desc.chunk_ref)?;
        if desc.expected_bytes == 0 || desc.expected_bytes > max_bytes_u64 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "chunk {} expected_bytes {} outside bound 1..={max_bytes_u64}",
                desc.chunk_ref, desc.expected_bytes
            )));
        }
        if let Some(prev_len) = expected.insert(desc.chunk_ref.clone(), desc.expected_bytes)
            && prev_len != desc.expected_bytes
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "conflicting expected_bytes for chunk {}: {prev_len} vs {}",
                desc.chunk_ref, desc.expected_bytes
            )));
        }
    }
    debug_assert!(expected.len() <= desired.len());
    debug_assert!(expected.values().all(|&len| len > 0 && len <= max_bytes_u64));
    Ok(expected)
}

fn collect_peer_map(
    peer_inventories: &[PeerChunkInventory],
) -> crate::failures::Result<std::collections::BTreeMap<String, std::collections::BTreeSet<String>>> {
    let mut peer_map = std::collections::BTreeMap::new();
    for inv in peer_inventories {
        if inv.peer_id.is_empty() {
            return Err(crate::failures::Failure::invalid_harness("peer inventory peer_id must not be empty"));
        }
        if peer_map.insert(inv.peer_id.clone(), inv.available_chunks.clone()).is_some() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "duplicate peer_id in transfer plan: {}",
                inv.peer_id
            )));
        }
    }
    Ok(peer_map)
}

fn candidate_peers(
    peer_map: &std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    direction: TransferDirection,
    chunk_ref: &str,
) -> Vec<String> {
    peer_map
        .iter()
        .filter(|&(_peer_id, avail)| match direction {
            TransferDirection::Pull => avail.contains(chunk_ref),
            TransferDirection::Push => !avail.contains(chunk_ref),
        })
        .map(|(peer_id, _avail)| peer_id.clone())
        .collect()
}
