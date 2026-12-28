//! Multi-peer pull/push content replication coordinator: pure deterministic state machine
//! ([`TransferCoordinatorState`]) paired with a verified transfer runner
//! ([`VerifiedReplicationRunner`]) backed by [`crate::blocks::PersistentBlobStore`].
//!
//! Guarantees:
//! - Deduplicates already-present verified BLAKE3 chunks before scheduling transfers.
//! - Verifies every received chunk against its expected BLAKE3 digest, exact declared length, and
//!   maximum payload bound BEFORE committing to persistent storage.
//! - Fails closed on corrupted, oversized, unexpected, malformed, or duplicate chunks.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::blocks::DEFAULT_MAX_BLOB_BYTES;
use crate::blocks::PersistentBlobStore;
use crate::blocks::validate_blob_ref;
use crate::failures::Failure;
use crate::failures::Result;

/// Default maximum chunks coordinated in a single replication batch.
pub const DEFAULT_MAX_CHUNKS_PER_BATCH: usize = 4_096;
/// Default maximum peers coordinated in a single replication batch.
pub const DEFAULT_MAX_REPLICATION_PEERS: usize = 64;

/// Direction of a multi-peer content replication batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferDirection {
    Pull,
    Push,
}

/// Content-addressed chunk target for replication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkDescriptor {
    pub chunk_ref: String,
    pub expected_bytes: u64,
}

/// Bounded configuration for [`TransferCoordinatorState`] and [`VerifiedReplicationRunner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferPlanConfig {
    pub max_chunk_bytes: usize,
    pub max_chunks_per_batch: usize,
    pub max_peers: usize,
}

impl Default for TransferPlanConfig {
    fn default() -> Self {
        Self {
            max_chunk_bytes: DEFAULT_MAX_BLOB_BYTES,
            max_chunks_per_batch: DEFAULT_MAX_CHUNKS_PER_BATCH,
            max_peers: DEFAULT_MAX_REPLICATION_PEERS,
        }
    }
}

impl TransferPlanConfig {
    /// Validate configuration bounds fail-closed.
    pub fn validate(&self) -> Result<()> {
        if self.max_chunk_bytes == 0 || self.max_chunk_bytes > DEFAULT_MAX_BLOB_BYTES {
            return Err(Failure::invalid_harness(format!(
                "transfer max_chunk_bytes must be within 1..={DEFAULT_MAX_BLOB_BYTES}"
            )));
        }
        if self.max_chunks_per_batch == 0 || self.max_chunks_per_batch > 65_536 {
            return Err(Failure::invalid_harness("transfer max_chunks_per_batch must be within 1..=65536"));
        }
        if self.max_peers == 0 || self.max_peers > 1_024 {
            return Err(Failure::invalid_harness("transfer max_peers must be within 1..=1024"));
        }
        Ok(())
    }
}

/// Declared chunk inventory of one remote peer (available chunks for Pull, or already-present
/// chunks on target peer for Push deduplication).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerChunkInventory {
    pub peer_id: String,
    pub available_chunks: BTreeSet<String>,
}

/// Explicit reason why a received chunk was rejected by the coordinator state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRejectionReason {
    InvalidChunkRef,
    UnexpectedChunk,
    DuplicateAlreadyCommitted,
    OversizedChunk,
    LengthMismatch,
    DigestMismatch,
}

/// Recorded rejection event for audit and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRejection {
    pub peer_id: String,
    pub chunk_ref: String,
    pub reason: TransferRejectionReason,
}

/// Deterministic decision returned by [`TransferCoordinatorState`] transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinatorDecision {
    CommitChunk {
        chunk_ref: String,
        from_peer: String,
    },
    RejectChunk {
        chunk_ref: String,
        from_peer: String,
        reason: TransferRejectionReason,
    },
    ReassignChunk {
        chunk_ref: String,
        next_peer: String,
    },
    UnrecoverableChunk {
        chunk_ref: String,
    },
}

/// Pure, deterministic state machine for multi-peer BLAKE3 chunk pull/push coordination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferCoordinatorState {
    direction: TransferDirection,
    config: TransferPlanConfig,
    expected: BTreeMap<String, u64>,
    already_present: BTreeSet<String>,
    pending_assignments: BTreeMap<String, String>,
    peer_sources: BTreeMap<String, Vec<String>>,
    failed_sources: BTreeMap<String, BTreeSet<String>>,
    committed: BTreeSet<String>,
    rejections: Vec<TransferRejection>,
}

impl TransferCoordinatorState {
    /// Plan a deterministic multi-peer transfer batch, deduplicating `already_present_refs` and
    /// balancing missing chunks across candidate peers in `peer_inventories`.
    pub fn plan(
        direction: TransferDirection,
        config: TransferPlanConfig,
        desired: &[ChunkDescriptor],
        already_present_refs: &BTreeSet<String>,
        peer_inventories: &[PeerChunkInventory],
    ) -> Result<Self> {
        config.validate()?;
        if desired.len() > config.max_chunks_per_batch {
            return Err(Failure::invalid_harness(format!(
                "transfer batch chunk count {} exceeds bound {}",
                desired.len(),
                config.max_chunks_per_batch
            )));
        }
        if peer_inventories.len() > config.max_peers {
            return Err(Failure::invalid_harness(format!(
                "transfer batch peer count {} exceeds bound {}",
                peer_inventories.len(),
                config.max_peers
            )));
        }

        let max_bytes_u64 = u64::try_from(config.max_chunk_bytes)
            .map_err(|_| Failure::invalid_harness("max_chunk_bytes does not fit u64"))?;
        let mut expected = BTreeMap::new();
        for desc in desired {
            let _digest = validate_blob_ref(&desc.chunk_ref)?;
            if desc.expected_bytes == 0 || desc.expected_bytes > max_bytes_u64 {
                return Err(Failure::invalid_harness(format!(
                    "chunk {} expected_bytes {} outside bound 1..={max_bytes_u64}",
                    desc.chunk_ref, desc.expected_bytes
                )));
            }
            if let Some(prev_len) = expected.insert(desc.chunk_ref.clone(), desc.expected_bytes)
                && prev_len != desc.expected_bytes
            {
                return Err(Failure::invalid_harness(format!(
                    "conflicting expected_bytes for chunk {}: {prev_len} vs {}",
                    desc.chunk_ref, desc.expected_bytes
                )));
            }
        }

        let mut peer_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for inv in peer_inventories {
            if inv.peer_id.is_empty() {
                return Err(Failure::invalid_harness("peer inventory peer_id must not be empty"));
            }
            if peer_map.insert(inv.peer_id.clone(), inv.available_chunks.clone()).is_some() {
                return Err(Failure::invalid_harness(format!("duplicate peer_id in transfer plan: {}", inv.peer_id)));
            }
        }

        let mut already_present = BTreeSet::new();
        let mut pending_assignments = BTreeMap::new();
        let mut peer_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut peer_load: BTreeMap<String, usize> = peer_map.keys().map(|id| (id.clone(), 0)).collect();

        for chunk_ref in expected.keys() {
            if already_present_refs.contains(chunk_ref) {
                already_present.insert(chunk_ref.clone());
                continue;
            }
            let candidates: Vec<String> = match direction {
                TransferDirection::Pull => peer_map
                    .iter()
                    .filter(|&(_peer_id, avail)| avail.contains(chunk_ref))
                    .map(|(peer_id, _avail)| peer_id.clone())
                    .collect(),
                TransferDirection::Push => peer_map
                    .iter()
                    .filter(|&(_peer_id, avail)| !avail.contains(chunk_ref))
                    .map(|(peer_id, _avail)| peer_id.clone())
                    .collect(),
            };
            if let Some(chosen) = candidates
                .iter()
                .min_by_key(|peer_id| (peer_load.get(*peer_id).copied().unwrap_or(usize::MAX), *peer_id))
                .cloned()
            {
                if let Some(load) = peer_load.get_mut(&chosen) {
                    *load = load.saturating_add(1);
                }
                pending_assignments.insert(chunk_ref.clone(), chosen);
            }
            peer_sources.insert(chunk_ref.clone(), candidates);
        }

        Ok(Self {
            direction,
            config,
            expected,
            already_present,
            pending_assignments,
            peer_sources,
            failed_sources: BTreeMap::new(),
            committed: BTreeSet::new(),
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
    pub fn pending_assignments(&self) -> &BTreeMap<String, String> {
        &self.pending_assignments
    }

    /// Chunks deduplicated as already present prior to transfer.
    #[must_use]
    pub fn already_present(&self) -> &BTreeSet<String> {
        &self.already_present
    }

    /// Chunks verified and committed during this transfer run.
    #[must_use]
    pub fn committed(&self) -> &BTreeSet<String> {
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

    /// Pure read-only validation of an incoming chunk BEFORE attempting durable persistence.
    ///
    /// Does not mutate `committed` or `pending_assignments`, so a subsequent storage failure never
    /// leaves an unpersisted chunk falsely marked committed.
    pub fn validate_incoming_chunk(
        &self,
        chunk_ref: &str,
        observed_ref: &str,
        observed_bytes: u64,
    ) -> std::result::Result<(), TransferRejectionReason> {
        if validate_blob_ref(chunk_ref).is_err() {
            return Err(TransferRejectionReason::InvalidChunkRef);
        }
        let Some(&expected_bytes) = self.expected.get(chunk_ref) else {
            return Err(TransferRejectionReason::UnexpectedChunk);
        };
        if self.already_present.contains(chunk_ref) || self.committed.contains(chunk_ref) {
            return Err(TransferRejectionReason::DuplicateAlreadyCommitted);
        }
        let max_bytes = u64::try_from(self.config.max_chunk_bytes).unwrap_or(u64::MAX);
        if observed_bytes == 0 || observed_bytes > max_bytes {
            return Err(TransferRejectionReason::OversizedChunk);
        }
        if observed_bytes != expected_bytes {
            return Err(TransferRejectionReason::LengthMismatch);
        }
        if observed_ref != chunk_ref {
            return Err(TransferRejectionReason::DigestMismatch);
        }
        Ok(())
    }

    /// Record a verified chunk as committed ONLY AFTER durable storage succeeded.
    pub fn mark_chunk_committed(&mut self, peer_id: &str, chunk_ref: &str) -> CoordinatorDecision {
        self.pending_assignments.remove(chunk_ref);
        self.committed.insert(chunk_ref.to_owned());
        CoordinatorDecision::CommitChunk {
            chunk_ref: chunk_ref.to_owned(),
            from_peer: peer_id.to_owned(),
        }
    }

    /// Record a rejected incoming chunk in the audit log.
    pub fn record_rejected_chunk(
        &mut self,
        peer_id: &str,
        chunk_ref: &str,
        reason: TransferRejectionReason,
    ) -> CoordinatorDecision {
        self.record_rejection(peer_id, chunk_ref, reason)
    }

    /// Pure transition evaluated when `peer_id` supplies a chunk claiming `chunk_ref` whose actual
    /// BLAKE3 digest is `observed_ref` and length is `observed_bytes`.
    pub fn on_chunk_received(
        &mut self,
        peer_id: &str,
        chunk_ref: &str,
        observed_ref: &str,
        observed_bytes: u64,
    ) -> CoordinatorDecision {
        match self.validate_incoming_chunk(chunk_ref, observed_ref, observed_bytes) {
            Ok(()) => self.mark_chunk_committed(peer_id, chunk_ref),
            Err(reason) => self.record_rejection(peer_id, chunk_ref, reason),
        }
    }

    /// Pure transition evaluated when `peer_id` fails to supply a valid `chunk_ref`: marks that
    /// peer failed for `chunk_ref` and fails over to the next healthy candidate peer if one exists.
    pub fn on_peer_failure(&mut self, peer_id: &str, chunk_ref: &str) -> CoordinatorDecision {
        self.failed_sources.entry(chunk_ref.to_owned()).or_default().insert(peer_id.to_owned());
        let failed = self.failed_sources.get(chunk_ref);
        let next_peer = self.peer_sources.get(chunk_ref).and_then(|peers| {
            peers.iter().find(|candidate| failed.is_none_or(|bad| !bad.contains(*candidate))).cloned()
        });
        match next_peer {
            Some(peer) => {
                self.pending_assignments.insert(chunk_ref.to_owned(), peer.clone());
                CoordinatorDecision::ReassignChunk {
                    chunk_ref: chunk_ref.to_owned(),
                    next_peer: peer,
                }
            }
            None => {
                self.pending_assignments.remove(chunk_ref);
                CoordinatorDecision::UnrecoverableChunk {
                    chunk_ref: chunk_ref.to_owned(),
                }
            }
        }
    }

    fn record_rejection(
        &mut self,
        peer_id: &str,
        chunk_ref: &str,
        reason: TransferRejectionReason,
    ) -> CoordinatorDecision {
        self.rejections.push(TransferRejection {
            peer_id: peer_id.to_owned(),
            chunk_ref: chunk_ref.to_owned(),
            reason,
        });
        CoordinatorDecision::RejectChunk {
            chunk_ref: chunk_ref.to_owned(),
            from_peer: peer_id.to_owned(),
            reason,
        }
    }
}

/// Transport port used by [`VerifiedReplicationRunner`] to fetch or push raw chunk bytes.
pub trait ChunkPeerTransport {
    fn pull_chunk(&mut self, peer_id: &str, chunk_ref: &str) -> Result<Vec<u8>>;
    fn push_chunk(&mut self, peer_id: &str, chunk_ref: &str, bytes: &[u8]) -> Result<()>;
}

/// Execution summary emitted by [`VerifiedReplicationRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferExecutionReport {
    pub direction: TransferDirection,
    pub deduplicated_chunks: BTreeSet<String>,
    pub committed_chunks: BTreeSet<String>,
    pub peer_assignments: BTreeMap<String, Vec<String>>,
    pub rejections: Vec<TransferRejection>,
}

/// Imperative runner executing [`TransferCoordinatorState`] plans against a capability-rooted
/// [`PersistentBlobStore`] and a multi-peer [`ChunkPeerTransport`].
#[derive(Debug, Clone, Copy, Default)]
pub struct VerifiedReplicationRunner;

impl VerifiedReplicationRunner {
    /// Pull all missing chunks in `desired` from `peer_inventories` into `local_store`.
    ///
    /// Deduplicates already-present verified BLAKE3 chunks, verifies every received chunk against
    /// its expected BLAKE3 digest & size bound before committing, fails over across peers on
    /// corrupted/oversized/unavailable chunks, and fails closed if any chunk cannot be recovered.
    pub fn run_pull(
        &self,
        local_store: &PersistentBlobStore,
        config: TransferPlanConfig,
        desired: &[ChunkDescriptor],
        peer_inventories: &[PeerChunkInventory],
        transport: &mut dyn ChunkPeerTransport,
    ) -> Result<TransferExecutionReport> {
        config.validate()?;
        let mut already_present = BTreeSet::new();
        for desc in desired {
            let _digest = validate_blob_ref(&desc.chunk_ref)?;
            if local_store.contains_verified(&desc.chunk_ref)? {
                let verified = local_store.get_verified(&desc.chunk_ref, Some(desc.expected_bytes))?;
                if verified.len() as u64 == desc.expected_bytes {
                    already_present.insert(desc.chunk_ref.clone());
                }
            }
        }

        let mut state = TransferCoordinatorState::plan(
            TransferDirection::Pull,
            config,
            desired,
            &already_present,
            peer_inventories,
        )?;
        let mut peer_assignments: BTreeMap<String, Vec<String>> = BTreeMap::new();

        while let Some((chunk_ref, peer_id)) =
            state.pending_assignments().iter().next().map(|(k, v)| (k.clone(), v.clone()))
        {
            match transport.pull_chunk(&peer_id, &chunk_ref) {
                Ok(bytes) => {
                    let byte_len = u64::try_from(bytes.len())
                        .map_err(|_| Failure::invalid_harness("pulled chunk length does not fit u64"))?;
                    let observed_ref = if bytes.len() <= config.max_chunk_bytes {
                        crate::codec::content_ref_from_bytes(&bytes)
                    } else {
                        // Oversized payload is rejected before hashing full untrusted buffer.
                        String::new()
                    };
                    match state.validate_incoming_chunk(&chunk_ref, &observed_ref, byte_len) {
                        Ok(()) => {
                            // Persist durably FIRST; only mark committed in coordinator state
                            // after `put_verified` succeeds.
                            let _outcome = local_store.put_verified(Some(&chunk_ref), &bytes)?;
                            let _decision = state.mark_chunk_committed(&peer_id, &chunk_ref);
                            peer_assignments.entry(peer_id).or_default().push(chunk_ref);
                        }
                        Err(reason) => {
                            let _decision = state.record_rejected_chunk(&peer_id, &chunk_ref, reason);
                            if let CoordinatorDecision::UnrecoverableChunk { .. } =
                                state.on_peer_failure(&peer_id, &chunk_ref)
                            {
                                return Err(Failure::invalid_harness(format!(
                                    "pull failed closed for chunk {chunk_ref} from peer {peer_id}: {reason:?}"
                                )));
                            }
                        }
                    }
                }
                Err(error) => {
                    if let CoordinatorDecision::UnrecoverableChunk { .. } = state.on_peer_failure(&peer_id, &chunk_ref)
                    {
                        return Err(Failure::invalid_harness(format!(
                            "pull exhausted all peers for chunk {chunk_ref}: {error}"
                        )));
                    }
                }
            }
        }

        if !state.is_complete() {
            return Err(Failure::invalid_harness(format!(
                "pull incomplete: missing chunks {:?}",
                state.missing_chunks()
            )));
        }

        Ok(TransferExecutionReport {
            direction: TransferDirection::Pull,
            deduplicated_chunks: state.already_present().clone(),
            committed_chunks: state.committed().clone(),
            peer_assignments,
            rejections: state.rejections().to_vec(),
        })
    }

    /// Push missing chunks from `local_store` to each peer in `peer_inventories` that lacks them,
    /// deduplicating chunks each target peer already holds and BLAKE3-verifying every local read.
    pub fn run_push(
        &self,
        local_store: &PersistentBlobStore,
        config: TransferPlanConfig,
        desired: &[ChunkDescriptor],
        peer_inventories: &[PeerChunkInventory],
        transport: &mut dyn ChunkPeerTransport,
    ) -> Result<TransferExecutionReport> {
        config.validate()?;
        if desired.len() > config.max_chunks_per_batch {
            return Err(Failure::invalid_harness("push batch exceeds max_chunks_per_batch"));
        }
        if peer_inventories.len() > config.max_peers {
            return Err(Failure::invalid_harness("push batch exceeds max_peers"));
        }

        let mut deduplicated_chunks = BTreeSet::new();
        let mut committed_chunks = BTreeSet::new();
        let mut peer_assignments: BTreeMap<String, Vec<String>> = BTreeMap::new();

        for desc in desired {
            let _digest = validate_blob_ref(&desc.chunk_ref)?;
            let mut needed_by_any = false;
            for peer in peer_inventories {
                if peer.peer_id.is_empty() {
                    return Err(Failure::invalid_harness("push peer_id must not be empty"));
                }
                if !peer.available_chunks.contains(&desc.chunk_ref) {
                    needed_by_any = true;
                }
            }
            if !needed_by_any {
                deduplicated_chunks.insert(desc.chunk_ref.clone());
                continue;
            }
            let bytes = local_store.get_verified(&desc.chunk_ref, Some(desc.expected_bytes))?;
            if bytes.len() > config.max_chunk_bytes {
                return Err(Failure::invalid_harness(format!(
                    "local chunk {} exceeds max_chunk_bytes {}",
                    desc.chunk_ref, config.max_chunk_bytes
                )));
            }
            for peer in peer_inventories {
                if peer.available_chunks.contains(&desc.chunk_ref) {
                    continue;
                }
                transport.push_chunk(&peer.peer_id, &desc.chunk_ref, &bytes)?;
                peer_assignments.entry(peer.peer_id.clone()).or_default().push(desc.chunk_ref.clone());
            }
            committed_chunks.insert(desc.chunk_ref.clone());
        }

        Ok(TransferExecutionReport {
            direction: TransferDirection::Push,
            deduplicated_chunks,
            committed_chunks,
            peer_assignments,
            rejections: Vec::new(),
        })
    }

    /// Receiver-side verified push gate: validates size bound and BLAKE3 digest against `state`
    /// BEFORE writing to `local_store`, rejecting corrupted, oversized, unexpected, malformed, or
    /// duplicate chunks fail-closed.
    pub fn ingest_pushed_chunk(
        &self,
        state: &mut TransferCoordinatorState,
        local_store: &PersistentBlobStore,
        peer_id: &str,
        chunk_ref: &str,
        bytes: &[u8],
    ) -> Result<CoordinatorDecision> {
        let byte_len =
            u64::try_from(bytes.len()).map_err(|_| Failure::invalid_harness("pushed chunk length does not fit u64"))?;
        let observed_ref = if bytes.len() <= state.config().max_chunk_bytes {
            crate::codec::content_ref_from_bytes(bytes)
        } else {
            String::new()
        };
        match state.validate_incoming_chunk(chunk_ref, &observed_ref, byte_len) {
            Ok(()) => {
                // Persist durably FIRST; if storage rejects or fails, `state` stays uncommitted
                // and retryable.
                let _outcome = local_store.put_verified(Some(chunk_ref), bytes)?;
                Ok(state.mark_chunk_committed(peer_id, chunk_ref))
            }
            Err(reason) => {
                let _decision = state.record_rejected_chunk(peer_id, chunk_ref, reason);
                Err(Failure::invalid_harness(format!(
                    "rejected pushed chunk {chunk_ref} from peer {peer_id}: {reason:?}"
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockMultiPeerTransport {
        peer_chunks: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
        pushed: Vec<(String, String, Vec<u8>)>,
        pull_calls: Vec<(String, String)>,
    }

    impl MockMultiPeerTransport {
        fn new() -> Self {
            Self {
                peer_chunks: BTreeMap::new(),
                pushed: Vec::new(),
                pull_calls: Vec::new(),
            }
        }

        fn insert_peer_chunk(&mut self, peer: &str, chunk_ref: &str, bytes: Vec<u8>) {
            self.peer_chunks.entry(peer.to_owned()).or_default().insert(chunk_ref.to_owned(), bytes);
        }
    }

    impl ChunkPeerTransport for MockMultiPeerTransport {
        fn pull_chunk(&mut self, peer_id: &str, chunk_ref: &str) -> Result<Vec<u8>> {
            self.pull_calls.push((peer_id.to_owned(), chunk_ref.to_owned()));
            self.peer_chunks
                .get(peer_id)
                .and_then(|chunks| chunks.get(chunk_ref))
                .cloned()
                .ok_or_else(|| Failure::invalid_harness(format!("peer {peer_id} lacks chunk {chunk_ref}")))
        }

        fn push_chunk(&mut self, peer_id: &str, chunk_ref: &str, bytes: &[u8]) -> Result<()> {
            self.pushed.push((peer_id.to_owned(), chunk_ref.to_owned(), bytes.to_vec()));
            Ok(())
        }
    }

    fn chunk(data: &[u8]) -> (ChunkDescriptor, Vec<u8>) {
        let bytes = data.to_vec();
        let chunk_ref = crate::codec::content_ref_from_bytes(&bytes);
        (
            ChunkDescriptor {
                chunk_ref,
                expected_bytes: bytes.len() as u64,
            },
            bytes,
        )
    }

    #[test]
    fn multi_peer_pull_deduplicates_present_chunks_verifies_blake3_and_fails_over_from_corrupt_peer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = PersistentBlobStore::open_with_max_bytes(dir.path(), 128).expect("open store");

        let (d1, b1) = chunk(b"chunk-one-already-local");
        let (d2, b2) = chunk(b"chunk-two-from-healthy-peer");
        let (d3, b3) = chunk(b"chunk-three-failover-target");

        // Pre-seed chunk 1 locally so it must be deduplicated (never pulled over network).
        store.put_verified(Some(&d1.chunk_ref), &b1).expect("seed d1");

        let mut transport = MockMultiPeerTransport::new();
        // peer-a serves CORRUPTED bytes for d3 and valid bytes for d2.
        transport.insert_peer_chunk("peer-a", &d2.chunk_ref, b2.clone());
        transport.insert_peer_chunk("peer-a", &d3.chunk_ref, vec![0xFF; b3.len()]);
        // peer-b serves valid bytes for d2 and d3.
        transport.insert_peer_chunk("peer-b", &d2.chunk_ref, b2.clone());
        transport.insert_peer_chunk("peer-b", &d3.chunk_ref, b3.clone());

        let inventories = vec![
            PeerChunkInventory {
                peer_id: "peer-a".to_owned(),
                available_chunks: [d1.chunk_ref.clone(), d2.chunk_ref.clone(), d3.chunk_ref.clone()]
                    .into_iter()
                    .collect(),
            },
            PeerChunkInventory {
                peer_id: "peer-b".to_owned(),
                available_chunks: [d2.chunk_ref.clone(), d3.chunk_ref.clone()].into_iter().collect(),
            },
        ];

        let runner = VerifiedReplicationRunner;
        let report = runner
            .run_pull(
                &store,
                TransferPlanConfig {
                    max_chunk_bytes: 128,
                    ..TransferPlanConfig::default()
                },
                &[d1.clone(), d2.clone(), d3.clone()],
                &inventories,
                &mut transport,
            )
            .expect("multi-peer pull should succeed via failover");

        assert_eq!(report.deduplicated_chunks, [d1.chunk_ref.clone()].into_iter().collect());
        assert_eq!(report.committed_chunks, [d2.chunk_ref.clone(), d3.chunk_ref.clone()].into_iter().collect());
        assert!(
            transport.pull_calls.iter().all(|(_, cref)| cref != &d1.chunk_ref),
            "already-present chunk d1 must never be pulled over the network"
        );
        assert_eq!(store.get_verified(&d2.chunk_ref, Some(d2.expected_bytes)).expect("read d2"), b2);
        assert_eq!(store.get_verified(&d3.chunk_ref, Some(d3.expected_bytes)).expect("read d3"), b3);

        // If ALL peers return corrupted bytes, pull must fail closed and leave store clean.
        let (d4, b4) = chunk(b"chunk-four-all-corrupt");
        let mut bad_transport = MockMultiPeerTransport::new();
        bad_transport.insert_peer_chunk("peer-a", &d4.chunk_ref, vec![0x00; b4.len()]);
        let bad_inv = vec![PeerChunkInventory {
            peer_id: "peer-a".to_owned(),
            available_chunks: [d4.chunk_ref.clone()].into_iter().collect(),
        }];
        let err = runner
            .run_pull(&store, TransferPlanConfig::default(), std::slice::from_ref(&d4), &bad_inv, &mut bad_transport)
            .expect_err("all-corrupt pull must fail closed");
        assert!(err.to_string().contains("DigestMismatch"), "unexpected error: {err}");
        assert!(!store.contains_verified(&d4.chunk_ref).expect("contains d4"), "corrupt chunk must not commit");
    }

    #[test]
    fn push_deduplicates_remote_peers_and_receiver_rejects_corrupt_oversized_unexpected_and_duplicate_chunks() {
        let src_dir = tempfile::tempdir().expect("src tempdir");
        let dst_dir = tempfile::tempdir().expect("dst tempdir");
        let src_store = PersistentBlobStore::open_with_max_bytes(src_dir.path(), 64).expect("open src");
        let dst_store = PersistentBlobStore::open_with_max_bytes(dst_dir.path(), 64).expect("open dst");

        let (d1, b1) = chunk(b"push-chunk-1");
        let (d2, b2) = chunk(b"push-chunk-2");
        src_store.put_verified(Some(&d1.chunk_ref), &b1).expect("put d1");
        src_store.put_verified(Some(&d2.chunk_ref), &b2).expect("put d2");

        // peer-1 already has d1; peer-2 has neither.
        let target_inventories = vec![
            PeerChunkInventory {
                peer_id: "peer-1".to_owned(),
                available_chunks: [d1.chunk_ref.clone()].into_iter().collect(),
            },
            PeerChunkInventory {
                peer_id: "peer-2".to_owned(),
                available_chunks: BTreeSet::new(),
            },
        ];

        let cfg = TransferPlanConfig {
            max_chunk_bytes: 64,
            ..TransferPlanConfig::default()
        };
        let runner = VerifiedReplicationRunner;
        let mut transport = MockMultiPeerTransport::new();
        let push_report = runner
            .run_push(&src_store, cfg, &[d1.clone(), d2.clone()], &target_inventories, &mut transport)
            .expect("push succeeds");
        assert_eq!(push_report.peer_assignments.get("peer-1"), Some(&vec![d2.chunk_ref.clone()]));
        assert_eq!(push_report.peer_assignments.get("peer-2"), Some(&vec![d1.chunk_ref.clone(), d2.chunk_ref.clone()]));

        // Receiver-side push state machine & verified ingest gate:
        let mut rx_state = TransferCoordinatorState::plan(
            TransferDirection::Push,
            cfg,
            &[d1.clone(), d2.clone()],
            &BTreeSet::new(),
            &[],
        )
        .expect("rx plan");

        // 1. Reject unexpected chunk ref.
        let (unexpected, unexpected_bytes) = chunk(b"unexpected-chunk");
        assert!(
            runner
                .ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", &unexpected.chunk_ref, &unexpected_bytes)
                .is_err()
        );
        assert!(!dst_store.contains_verified(&unexpected.chunk_ref).expect("unexpected absent"));

        // 2. Reject path traversal chunk ref.
        assert!(runner.ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", "../escape", b"evil").is_err());

        // 3. Reject oversized payload.
        assert!(
            runner
                .ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", &d1.chunk_ref, &[0xAB; 65])
                .is_err()
        );

        // 4. Reject corrupted BLAKE3 payload of exact expected length.
        let mut bad_b1 = b1.clone();
        bad_b1[0] ^= 0xFF;
        assert!(runner.ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", &d1.chunk_ref, &bad_b1).is_err());
        assert!(!dst_store.contains_verified(&d1.chunk_ref).expect("corrupt not persisted"));

        // 5. Admit valid d1, then reject duplicate push of already-committed d1!
        let committed = runner
            .ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", &d1.chunk_ref, &b1)
            .expect("valid d1 commits");
        assert_eq!(committed, CoordinatorDecision::CommitChunk {
            chunk_ref: d1.chunk_ref.clone(),
            from_peer: "peer-src".to_owned(),
        });
        assert!(
            runner.ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", &d1.chunk_ref, &b1).is_err(),
            "duplicate push of already-committed chunk must fail closed"
        );
        assert_eq!(rx_state.rejections().len(), 5);

        // 6. Admit valid d2 -> transfer complete!
        let _ = runner
            .ingest_pushed_chunk(&mut rx_state, &dst_store, "peer-src", &d2.chunk_ref, &b2)
            .expect("valid d2 commits");
        assert!(rx_state.is_complete());
        assert_eq!(dst_store.get_verified(&d1.chunk_ref, Some(d1.expected_bytes)).expect("dst d1"), b1);
        assert_eq!(dst_store.get_verified(&d2.chunk_ref, Some(d2.expected_bytes)).expect("dst d2"), b2);
    }

    #[test]
    fn storage_write_failure_leaves_coordinator_uncommitted_and_retryable() {
        let tiny_dir = tempfile::tempdir().expect("tiny tempdir");
        let ok_dir = tempfile::tempdir().expect("ok tempdir");
        // Store rejects payloads > 8 bytes while the coordinator config admits up to 64 bytes.
        let tiny_store = PersistentBlobStore::open_with_max_bytes(tiny_dir.path(), 8).expect("open tiny store");
        let ok_store = PersistentBlobStore::open_with_max_bytes(ok_dir.path(), 64).expect("open ok store");

        let (d1, b1) = chunk(b"sixteen-byte-ok!");
        let cfg = TransferPlanConfig {
            max_chunk_bytes: 64,
            ..TransferPlanConfig::default()
        };
        let mut rx_state = TransferCoordinatorState::plan(
            TransferDirection::Push,
            cfg,
            std::slice::from_ref(&d1),
            &BTreeSet::new(),
            &[],
        )
        .expect("plan");

        let runner = VerifiedReplicationRunner;
        let err = runner
            .ingest_pushed_chunk(&mut rx_state, &tiny_store, "peer-src", &d1.chunk_ref, &b1)
            .expect_err("storage bound failure must return Err");
        assert!(err.to_string().contains("exceeds bound"), "unexpected err: {err}");
        assert!(rx_state.committed().is_empty(), "failed persistence must NOT mark chunk committed");
        assert!(!rx_state.is_complete(), "coordinator must remain incomplete after storage failure");
        assert_eq!(rx_state.missing_chunks(), vec![d1.chunk_ref.clone()]);

        // Retrying the exact same chunk against a healthy store succeeds cleanly!
        let decision = runner
            .ingest_pushed_chunk(&mut rx_state, &ok_store, "peer-src", &d1.chunk_ref, &b1)
            .expect("retry after storage failure must succeed");
        assert_eq!(decision, CoordinatorDecision::CommitChunk {
            chunk_ref: d1.chunk_ref.clone(),
            from_peer: "peer-src".to_owned(),
        });
        assert!(rx_state.is_complete());
        assert_eq!(ok_store.get_verified(&d1.chunk_ref, Some(d1.expected_bytes)).expect("ok read"), b1);
    }
}
