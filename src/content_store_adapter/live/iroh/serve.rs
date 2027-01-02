//! Handle-rooted durable `/iroh-bytes/4` protocol handler.
//!
//! Anchors blob persistence strictly through an open `cap-std` directory handle
//! (`CapabilityChunkRoot` / `NodeStateRoot::chunk_store`), surviving outer root-path
//! replacement without ambient path reconstruction, enforcing pre-chunk Basalt/UCAN
//! authorization and pre-write direct-only path affinity before streaming Bao chunks.

// r[impl molten.content_store.durable_iroh_blobs_streaming]

use iroh::protocol::ProtocolHandler;

/// Payloads larger than 64 KiB travel as compact BLAKE3 refs over control streams
/// and stream Bao-verified bytes over `/iroh-bytes/4`.
pub const CONTROL_FRAME_BLOB_REF_THRESHOLD_BYTES: usize = 64 * 1024;

const MAX_PROVIDER_CONCURRENT_STREAMS: usize = 64;
const STREAM_WRITE_CHUNK_BYTES: usize = 16 * 1024;

/// Path affinity policy enforced BEFORE writing bulk Bao chunks onto a provider stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkStreamPathPolicy {
    /// Require an actively selected direct IP path (never spilling onto relay egress).
    DirectOnly,
    /// Permit any admitted connection path.
    AnyAdmittedPath,
}

/// Compact content-addressed reference representing a durably stored blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableBlobRef {
    pub blob_ref: String,
    pub iroh_hash: iroh_blobs::Hash,
    pub byte_len: u64,
    pub exceeds_control_frame_bound: bool,
}

impl DurableBlobRef {
    /// Construct a [`DurableBlobRef`] from a verified durable put outcome.
    #[must_use]
    pub fn from_put_outcome(outcome: &crate::blocks::BlobPutOutcome) -> Self {
        let threshold = CONTROL_FRAME_BLOB_REF_THRESHOLD_BYTES as u64;
        Self {
            blob_ref: outcome.blob_ref.clone(),
            iroh_hash: outcome.iroh_hash,
            byte_len: outcome.byte_len,
            exceeds_control_frame_bound: outcome.byte_len > threshold,
        }
    }
}

/// Atomic audit counters observed on [`DurableBlobProtocolHandler`].
#[derive(Debug, Default)]
pub struct ProviderMetrics {
    served_requests: std::sync::atomic::AtomicU64,
    permission_denials: std::sync::atomic::AtomicU64,
    path_policy_denials: std::sync::atomic::AtomicU64,
    bytes_written_on_wire: std::sync::atomic::AtomicU64,
}

impl ProviderMetrics {
    #[must_use]
    pub fn served_requests(&self) -> u64 {
        self.served_requests.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[must_use]
    pub fn permission_denials(&self) -> u64 {
        self.permission_denials.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[must_use]
    pub fn path_policy_denials(&self) -> u64 {
        self.path_policy_denials.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[must_use]
    pub fn bytes_written_on_wire(&self) -> u64 {
        self.bytes_written_on_wire.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// Planted test-only provider faults for negative-control verification.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProviderFault {
    #[default]
    None,
    CorruptEncodedByteAt(usize),
    SimulateDirectPathLost,
}

/// Aspen-owned `/iroh-bytes/4` protocol handler backed by a capability-rooted
/// [`crate::blocks::PersistentBlobStore`].
#[derive(Debug, Clone)]
pub struct DurableBlobProtocolHandler {
    store: std::sync::Arc<crate::blocks::PersistentBlobStore>,
    access_gate: super::auth::ProviderAccessGate,
    path_policy: BulkStreamPathPolicy,
    stream_permits: std::sync::Arc<tokio::sync::Semaphore>,
    metrics: std::sync::Arc<ProviderMetrics>,
    #[cfg(test)]
    fault: std::sync::Arc<std::sync::Mutex<ProviderFault>>,
}

impl DurableBlobProtocolHandler {
    /// Construct a new handler anchored to `store`'s open capability directory handle.
    #[must_use]
    pub fn new(
        store: std::sync::Arc<crate::blocks::PersistentBlobStore>,
        access_gate: super::auth::ProviderAccessGate,
        path_policy: BulkStreamPathPolicy,
    ) -> Self {
        Self {
            store,
            access_gate,
            path_policy,
            stream_permits: std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_PROVIDER_CONCURRENT_STREAMS)),
            metrics: std::sync::Arc::new(ProviderMetrics::default()),
            #[cfg(test)]
            fault: std::sync::Arc::new(std::sync::Mutex::new(ProviderFault::None)),
        }
    }

    /// Observe atomic audit counters for this handler.
    #[must_use]
    pub fn metrics(&self) -> &std::sync::Arc<ProviderMetrics> {
        &self.metrics
    }

    #[cfg(test)]
    pub fn set_fault(&self, next: ProviderFault) {
        if let Ok(mut guard) = self.fault.lock() {
            *guard = next;
        }
    }

    #[cfg(test)]
    fn active_fault(&self) -> ProviderFault {
        self.fault.lock().map_or(ProviderFault::None, |guard| *guard)
    }

    fn has_admitted_direct_path(&self, connection: &iroh::endpoint::Connection) -> bool {
        #[cfg(test)]
        if matches!(self.active_fault(), ProviderFault::SimulateDirectPathLost) {
            return false;
        }
        connection.paths().iter().any(|path| path.is_selected() && path.is_ip() && !path.is_relay())
    }

    async fn handle_stream(
        &self,
        connection: iroh::endpoint::Connection,
        mut send: iroh::endpoint::SendStream,
        mut recv: iroh::endpoint::RecvStream,
    ) {
        let request = match iroh_blobs::protocol::Request::read_async(&mut recv).await {
            Ok((request, _size)) => request,
            Err(_) => {
                abort_stream(&mut send, &mut recv, iroh_blobs::protocol::ERR_INTERNAL);
                return;
            }
        };
        let iroh_blobs::protocol::Request::Get(get_request) = request else {
            self.metrics.permission_denials.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            abort_stream(&mut send, &mut recv, iroh_blobs::protocol::ERR_PERMISSION);
            return;
        };
        // Pre-chunk authorization gate: evaluate Basalt/UCAN BEFORE reading storage or writing bytes.
        let remote_id = connection.remote_id();
        if let Err(reason) = self.access_gate.authorize_read(remote_id, get_request.hash) {
            let code = abort_reason_code(reason);
            if reason == iroh_blobs::provider::events::AbortReason::Permission {
                self.metrics.permission_denials.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            abort_stream(&mut send, &mut recv, code);
            return;
        }
        // Pre-write path affinity gate: fail closed before streaming any bulk bytes if direct path is lost.
        if self.path_policy == BulkStreamPathPolicy::DirectOnly && !self.has_admitted_direct_path(&connection) {
            self.metrics.path_policy_denials.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            abort_stream(&mut send, &mut recv, iroh_blobs::protocol::ERR_LIMIT);
            return;
        }
        let encoded = match self.encode_verified_blob_response(&get_request) {
            Ok(encoded) => encoded,
            Err(code) => {
                abort_stream(&mut send, &mut recv, code);
                return;
            }
        };
        debug_assert!(encoded.len() >= 8);
        debug_assert!(
            self.path_policy != BulkStreamPathPolicy::DirectOnly || self.has_admitted_direct_path(&connection)
        );
        self.stream_encoded_response(&mut send, &encoded).await;
    }

    fn encode_verified_blob_response(
        &self,
        get_request: &iroh_blobs::protocol::GetRequest,
    ) -> std::result::Result<Vec<u8>, iroh::endpoint::VarInt> {
        let blob_ref = crate::blocks::ref_from_iroh_hash(get_request.hash);
        let bytes = self.store.get_verified(&blob_ref, None).map_err(|_| iroh_blobs::protocol::ERR_INTERNAL)?;
        let Some((offset, ranges)) = get_request.ranges.iter_non_empty_infinite().next() else {
            return Err(iroh_blobs::protocol::ERR_INTERNAL);
        };
        if offset != 0 {
            return Err(iroh_blobs::protocol::ERR_PERMISSION);
        }
        let outboard = bao_tree::io::outboard::PreOrderMemOutboard::create(&bytes, iroh_blobs::store::IROH_BLOCK_SIZE);
        if outboard.root.as_bytes() != get_request.hash.as_bytes() {
            return Err(iroh_blobs::protocol::ERR_INTERNAL);
        }
        let byte_len = u64::try_from(bytes.len()).map_err(|_| iroh_blobs::protocol::ERR_INTERNAL)?;
        let mut encoded = Vec::with_capacity(bytes.len().saturating_add(128));
        encoded.extend_from_slice(&byte_len.to_le_bytes());
        bao_tree::io::sync::encode_ranges_validated(bytes.as_slice(), &outboard, ranges, &mut encoded)
            .map_err(|_| iroh_blobs::protocol::ERR_INTERNAL)?;
        #[cfg(test)]
        if let ProviderFault::CorruptEncodedByteAt(index) = self.active_fault()
            && let Some(slot) = encoded.get_mut(index)
        {
            *slot ^= 0xFF;
        }
        debug_assert_eq!(outboard.root.as_bytes(), get_request.hash.as_bytes());
        debug_assert!(encoded.len() >= 8);
        Ok(encoded)
    }

    async fn stream_encoded_response(&self, send: &mut iroh::endpoint::SendStream, encoded: &[u8]) {
        for slice in encoded.chunks(STREAM_WRITE_CHUNK_BYTES) {
            if send.write_all(slice).await.is_err() {
                reset_send_stream(send, iroh_blobs::protocol::ERR_INTERNAL);
                return;
            }
            if let Ok(len_u64) = u64::try_from(slice.len()) {
                self.metrics.bytes_written_on_wire.fetch_add(len_u64, std::sync::atomic::Ordering::SeqCst);
            }
        }
        if send.finish().is_err() {
            return;
        }
        self.metrics.served_requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Err(err) = send.stopped().await {
            tracing::debug!(?err, "provider send stream closed while awaiting peer stop");
        }
    }
}

impl ProtocolHandler for DurableBlobProtocolHandler {
    async fn accept(
        &self,
        connection: iroh::endpoint::Connection,
    ) -> std::result::Result<(), iroh::protocol::AcceptError> {
        let mut join_set = tokio::task::JoinSet::new();
        while let Ok((mut send, recv)) = connection.accept_bi().await {
            let Ok(permit) = std::sync::Arc::clone(&self.stream_permits).acquire_owned().await else {
                reset_send_stream(&mut send, iroh_blobs::protocol::ERR_LIMIT);
                break;
            };
            let handler = self.clone();
            let conn = connection.clone();
            join_set.spawn(async move {
                let _permit = permit;
                handler.handle_stream(conn, send, recv).await;
            });
        }
        while join_set.join_next().await.is_some() {}
        Ok(())
    }
}

fn abort_stream(
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
    code: iroh::endpoint::VarInt,
) {
    reset_send_stream(send, code);
    if let Err(err) = recv.stop(code) {
        tracing::debug!(?err, ?code, "provider recv stream stop failed");
    }
}

fn reset_send_stream(send: &mut iroh::endpoint::SendStream, code: iroh::endpoint::VarInt) {
    if let Err(err) = send.reset(code) {
        tracing::debug!(?err, ?code, "provider send stream reset failed");
    }
}

const fn abort_reason_code(reason: iroh_blobs::provider::events::AbortReason) -> iroh::endpoint::VarInt {
    match reason {
        iroh_blobs::provider::events::AbortReason::Permission => iroh_blobs::protocol::ERR_PERMISSION,
        iroh_blobs::provider::events::AbortReason::RateLimited => iroh_blobs::protocol::ERR_LIMIT,
    }
}
