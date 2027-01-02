use super::*;

/// Peer identifier and content chunk reference for transport operations and state transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerChunkRef<'a> {
    pub peer_id: &'a str,
    pub chunk_ref: &'a str,
}

/// Incoming chunk reference, observed BLAKE3 digest, and payload byte length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncomingChunkSpec<'a> {
    pub chunk_ref: &'a str,
    pub observed_ref: &'a str,
    pub observed_bytes: u64,
}

/// Transport port used by [`VerifiedTransferExecutor`] to fetch or push raw chunk bytes.
pub trait ChunkPeerTransport {
    fn pull_chunk(&mut self, target: PeerChunkRef<'_>) -> crate::failures::Result<Vec<u8>>;
    fn push_chunk(&mut self, target: PeerChunkRef<'_>, bytes: &[u8]) -> crate::failures::Result<()>;
}

/// Execution summary emitted by [`VerifiedTransferExecutor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferExecutionReport {
    pub direction: TransferDirection,
    pub deduplicated_chunks: std::collections::BTreeSet<String>,
    pub committed_chunks: std::collections::BTreeSet<String>,
    pub peer_assignments: std::collections::BTreeMap<String, Vec<String>>,
    pub rejections: Vec<TransferRejection>,
}

/// Imperative executor running [`TransferPlanTracker`] plans against a capability-rooted
/// [`crate::blocks::PersistentBlobStore`] and a multi-peer [`ChunkPeerTransport`].
#[derive(Debug, Clone, Copy, Default)]
pub struct VerifiedTransferExecutor;

impl VerifiedTransferExecutor {
    /// Pull all missing chunks in `desired` from `peer_inventories` into `local_store`.
    ///
    /// Deduplicates already-present verified BLAKE3 chunks, verifies every received chunk against
    /// its expected BLAKE3 digest & size bound before committing, fails over across peers on
    /// corrupted/oversized/unavailable chunks, and fails closed if any chunk cannot be recovered.
    pub fn run_pull(
        &self,
        local_store: &crate::blocks::PersistentBlobStore,
        config: TransferPlanConfig,
        desired: &[ChunkDescriptor],
        peer_inventories: &[PeerChunkInventory],
        transport: &mut dyn ChunkPeerTransport,
    ) -> crate::failures::Result<TransferExecutionReport> {
        config.validate()?;
        let mut already_present = std::collections::BTreeSet::new();
        for desc in desired {
            let _digest = crate::blocks::validate_blob_ref(&desc.chunk_ref)?;
            if local_store.contains_verified(&desc.chunk_ref)? {
                let verified = local_store.get_verified(&desc.chunk_ref, Some(desc.expected_bytes))?;
                if verified.len() as u64 == desc.expected_bytes {
                    already_present.insert(desc.chunk_ref.clone());
                }
            }
        }

        let mut state =
            TransferPlanTracker::plan(TransferDirection::Pull, config, desired, &already_present, peer_inventories)?;
        let mut peer_assignments: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();

        while let Some((chunk_ref, peer_id)) =
            state.pending_assignments().iter().next().map(|(k, v)| (k.clone(), v.clone()))
        {
            pull_one_chunk(
                &mut PullStep {
                    state: &mut state,
                    local_store,
                    max_chunk_bytes: config.max_chunk_bytes,
                    transport,
                    peer_assignments: &mut peer_assignments,
                },
                PeerChunkRef {
                    peer_id: &peer_id,
                    chunk_ref: &chunk_ref,
                },
            )?;
        }

        if !state.is_complete() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "pull incomplete: missing chunks {:?}",
                state.missing_chunks()
            )));
        }

        debug_assert!(state.is_complete());
        debug_assert!(state.pending_assignments().is_empty());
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
        local_store: &crate::blocks::PersistentBlobStore,
        config: TransferPlanConfig,
        desired: &[ChunkDescriptor],
        peer_inventories: &[PeerChunkInventory],
        transport: &mut dyn ChunkPeerTransport,
    ) -> crate::failures::Result<TransferExecutionReport> {
        config.validate()?;
        if desired.len() > config.max_chunks_per_batch {
            return Err(crate::failures::Failure::invalid_harness("push batch exceeds max_chunks_per_batch"));
        }
        if peer_inventories.len() > config.max_peers {
            return Err(crate::failures::Failure::invalid_harness("push batch exceeds max_peers"));
        }

        let mut deduplicated_chunks = std::collections::BTreeSet::new();
        let mut committed_chunks = std::collections::BTreeSet::new();
        let mut peer_assignments: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();

        for desc in desired {
            let _digest = crate::blocks::validate_blob_ref(&desc.chunk_ref)?;
            let mut is_needed_by_any = false;
            for peer in peer_inventories {
                if peer.peer_id.is_empty() {
                    return Err(crate::failures::Failure::invalid_harness("push peer_id must not be empty"));
                }
                if !peer.available_chunks.contains(&desc.chunk_ref) {
                    is_needed_by_any = true;
                }
            }
            if !is_needed_by_any {
                deduplicated_chunks.insert(desc.chunk_ref.clone());
                continue;
            }
            let bytes = local_store.get_verified(&desc.chunk_ref, Some(desc.expected_bytes))?;
            if bytes.len() > config.max_chunk_bytes {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "local chunk {} exceeds max_chunk_bytes {}",
                    desc.chunk_ref, config.max_chunk_bytes
                )));
            }
            for peer in peer_inventories {
                if peer.available_chunks.contains(&desc.chunk_ref) {
                    continue;
                }
                transport.push_chunk(
                    PeerChunkRef {
                        peer_id: &peer.peer_id,
                        chunk_ref: &desc.chunk_ref,
                    },
                    &bytes,
                )?;
                peer_assignments.entry(peer.peer_id.clone()).or_default().push(desc.chunk_ref.clone());
            }
            committed_chunks.insert(desc.chunk_ref.clone());
        }

        debug_assert!(desired.len() <= config.max_chunks_per_batch);
        debug_assert!(peer_inventories.len() <= config.max_peers);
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
        state: &mut TransferPlanTracker,
        local_store: &crate::blocks::PersistentBlobStore,
        target: PeerChunkRef<'_>,
        bytes: &[u8],
    ) -> crate::failures::Result<TransferDecision> {
        let byte_len = u64::try_from(bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("pushed chunk length does not fit u64"))?;
        let observed_ref = if bytes.len() <= state.config().max_chunk_bytes {
            crate::codec::content_ref_from_bytes(bytes)
        } else {
            String::new()
        };
        let incoming = IncomingChunkSpec {
            chunk_ref: target.chunk_ref,
            observed_ref: &observed_ref,
            observed_bytes: byte_len,
        };
        match state.validate_incoming_chunk(incoming) {
            Ok(()) => {
                debug_assert_eq!(observed_ref, target.chunk_ref);
                debug_assert!(bytes.len() <= state.config().max_chunk_bytes);
                // Persist durably FIRST; if storage rejects or fails, `state` stays uncommitted
                // and retryable.
                let _outcome = local_store.put_verified(Some(target.chunk_ref), bytes)?;
                Ok(state.mark_chunk_committed(target))
            }
            Err(reason) => {
                let _decision = state.record_rejected_chunk(target, reason);
                Err(crate::failures::Failure::invalid_harness(format!(
                    "rejected pushed chunk {} from peer {}: {reason:?}",
                    target.chunk_ref, target.peer_id
                )))
            }
        }
    }
}

struct PullStep<'a> {
    state: &'a mut TransferPlanTracker,
    local_store: &'a crate::blocks::PersistentBlobStore,
    max_chunk_bytes: usize,
    transport: &'a mut dyn ChunkPeerTransport,
    peer_assignments: &'a mut std::collections::BTreeMap<String, Vec<String>>,
}

fn pull_one_chunk(step: &mut PullStep<'_>, target: PeerChunkRef<'_>) -> crate::failures::Result<()> {
    let bytes = match step.transport.pull_chunk(target) {
        Ok(bytes) => bytes,
        Err(error) => {
            if let TransferDecision::UnrecoverableChunk { .. } = step.state.on_peer_failure(target) {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "pull exhausted all peers for chunk {}: {error}",
                    target.chunk_ref
                )));
            }
            return Ok(());
        }
    };
    let byte_len = u64::try_from(bytes.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("pulled chunk length does not fit u64"))?;
    let observed_ref = if bytes.len() <= step.max_chunk_bytes {
        crate::codec::content_ref_from_bytes(&bytes)
    } else {
        String::new()
    };
    let incoming = IncomingChunkSpec {
        chunk_ref: target.chunk_ref,
        observed_ref: &observed_ref,
        observed_bytes: byte_len,
    };
    match step.state.validate_incoming_chunk(incoming) {
        Ok(()) => {
            debug_assert_eq!(observed_ref, target.chunk_ref);
            debug_assert!(bytes.len() <= step.max_chunk_bytes);
            let _outcome = step.local_store.put_verified(Some(target.chunk_ref), &bytes)?;
            let _decision = step.state.mark_chunk_committed(target);
            step.peer_assignments
                .entry(target.peer_id.to_owned())
                .or_default()
                .push(target.chunk_ref.to_owned());
        }
        Err(reason) => {
            let _decision = step.state.record_rejected_chunk(target, reason);
            if let TransferDecision::UnrecoverableChunk { .. } = step.state.on_peer_failure(target) {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "pull failed closed for chunk {} from peer {}: {reason:?}",
                    target.chunk_ref, target.peer_id
                )));
            }
        }
    }
    Ok(())
}
