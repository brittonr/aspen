//! Outbound multiplexed bidirectional request sends, sibling-stream cancellation, and
//! unidirectional non-quorum heartbeat sends for [`IrohPeerMesh`].

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;

impl IrohPeerMesh {
    /// Sends one multiplexed bidirectional frame over the pooled `(EndpointId, Alpn, Generation)`
    /// connection and classifies the compact `(stream_id, sequence, payload_blake3)` ACK through
    /// pure-core `MultiplexAckTracker` + `classify_compact_ack`.
    pub async fn send_request(
        &self,
        target: &PeerTargetAddr,
        sequence: MeshFrameSequence,
        payload: &[u8],
        now_ms: MeshTickMs,
    ) -> Result<SendReceipt, FrameError> {
        let payload_len = u64::try_from(payload.len()).map_err(|_| FrameError::Malformed("payload-u64"))?;
        if payload_len == 0 || payload_len > self.config.bounds.max_frame_bytes.get() {
            return Err(FrameError::Pool(MeshPoolIssue::BoundExceeded {
                field: "max-frame-bytes",
                actual: payload_len,
                maximum: self.config.bounds.max_frame_bytes.get(),
            }));
        }
        let (key, connection, is_connection_reused) = self.acquire_or_dial(target, now_ms).await?;
        let raw_id = self.next_stream_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let stream_id = MeshStreamId::new(raw_id).map_err(FrameError::Pool)?;
        let payload_digest = AckDigest::from_payload(payload);
        let submission = PendingFrameSubmission {
            stream_id,
            sequence,
            payload_blake3: payload_digest,
            progress: SubmissionProgress::PreSubmit,
        };
        self.reserve_bidi_and_register(&key, submission, now_ms).await?;

        let frame = RequestFrame {
            stream_id,
            sequence,
            generation: key.generation,
            payload,
        };
        let observation = self.execute_bidi_stream(&connection, frame).await;
        let verdict = self.finish_bidi_stream(&key, stream_id, &observation).await?;
        debug_assert!(payload_len > 0);
        debug_assert!(payload_len <= self.config.bounds.max_frame_bytes.get());
        Ok(SendReceipt {
            stream_id,
            sequence,
            generation: key.generation,
            payload_digest,
            verdict,
            is_connection_reused,
        })
    }

    /// Cancels a single in-flight stream in the tracker without disturbing healthy sibling streams.
    pub async fn cancel_inflight_stream(&self, stream_id: MeshStreamId) -> Result<CompactAckVerdict, FrameError> {
        let mut guard = self.inner.lock().await;
        let resolved = resolve_stream_observation(&guard.ack_tracker, stream_id, &FrameAckObservation::StreamCancelled)
            .map_err(FrameError::Pool)?;
        guard.ack_tracker = resolved.next_tracker;
        Ok(resolved.verdict)
    }

    /// Returns the IDs of all currently tracked in-flight bidirectional streams.
    pub async fn pending_stream_ids(&self) -> Vec<MeshStreamId> {
        self.inner.lock().await.ack_tracker.pending.keys().copied().collect()
    }

    /// Sends one advisory unidirectional heartbeat liveness frame, enforcing that unidirectional
    /// streams NEVER earn consensus quorum credit.
    pub async fn send_heartbeat(
        &self,
        target: &PeerTargetAddr,
        sequence: MeshFrameSequence,
        now_ms: MeshTickMs,
    ) -> Result<HeartbeatReceipt, FrameError> {
        let quorum_verdict = evaluate_stream_quorum_eligibility(
            MeshStreamKind::UnidirectionalHeartbeat,
            ConsensusQuorumRole::RaftAppendEntries,
        );
        let (key, connection, _) = self.acquire_or_dial(target, now_ms).await?;
        {
            let mut guard = self.inner.lock().await;
            guard.pool_state =
                reserve_pool_stream(&guard.pool_state, &key, MeshStreamKind::UnidirectionalHeartbeat, now_ms)
                    .map_err(FrameError::Pool)?;
        }
        let send_res = async {
            let mut send = tokio::time::timeout(self.config.io_timeout, connection.open_uni())
                .await
                .map_err(|_| FrameError::Timeout("open-uni"))?
                .map_err(|err| FrameError::TransportIo(err.to_string()))?;
            write_heartbeat_frame(&mut send, key.generation, sequence, now_ms, self.config.io_timeout).await
        }
        .await;
        self.release_stream_slot(&key, MeshStreamKind::UnidirectionalHeartbeat).await?;
        send_res?;
        debug_assert!(!self.config.io_timeout.is_zero());
        debug_assert_eq!(key.alpn, MeshAlpn::mesh_pool_v2());
        Ok(HeartbeatReceipt {
            generation: key.generation,
            sequence,
            quorum_verdict,
        })
    }

    async fn reserve_bidi_and_register(
        &self,
        key: &PoolConnectionKey,
        submission: PendingFrameSubmission,
        now_ms: MeshTickMs,
    ) -> Result<(), FrameError> {
        let mut guard = self.inner.lock().await;
        let next_pool = reserve_pool_stream(&guard.pool_state, key, MeshStreamKind::BidirectionalRequest, now_ms)
            .map_err(FrameError::Pool)?;
        let next_tracker = register_pending_frame(&guard.ack_tracker, submission).map_err(FrameError::Pool)?;
        guard.pool_state = next_pool;
        guard.ack_tracker = next_tracker;
        Ok(())
    }

    async fn execute_bidi_stream(
        &self,
        connection: &iroh::endpoint::Connection,
        frame: RequestFrame<'_>,
    ) -> FrameAckObservation {
        let opened = tokio::time::timeout(self.config.io_timeout, connection.open_bi()).await;
        let (mut send, mut receive) = match opened {
            Ok(Ok(pair)) => pair,
            Ok(Err(_)) => return FrameAckObservation::ConnectionClosed,
            Err(_) => return FrameAckObservation::AckTimedOut,
        };
        if self.advance_progress(frame.stream_id, SubmissionProgress::OpenStarted).await.is_err() {
            return FrameAckObservation::StreamCancelled;
        }
        let wrote = write_request(&mut send, frame, self.config.io_timeout).await;
        if self.advance_progress(frame.stream_id, SubmissionProgress::Submitted).await.is_err() {
            return FrameAckObservation::StreamCancelled;
        }
        if let Err(err) = wrote {
            return match err {
                FrameError::Timeout(_) => FrameAckObservation::AckTimedOut,
                _ => FrameAckObservation::StreamReset,
            };
        }
        debug_assert!(!frame.payload.is_empty());
        debug_assert!(!self.config.io_timeout.is_zero());
        match read_compact_ack(&mut receive, self.config.io_timeout).await {
            Ok(ack) => FrameAckObservation::AckReceived(ack),
            Err(FrameError::Timeout(_)) => FrameAckObservation::AckTimedOut,
            Err(_) => FrameAckObservation::StreamReset,
        }
    }

    async fn advance_progress(&self, stream_id: MeshStreamId, progress: SubmissionProgress) -> Result<(), FrameError> {
        let mut guard = self.inner.lock().await;
        guard.ack_tracker =
            advance_submission_progress(&guard.ack_tracker, stream_id, progress).map_err(FrameError::Pool)?;
        Ok(())
    }

    async fn finish_bidi_stream(
        &self,
        key: &PoolConnectionKey,
        stream_id: MeshStreamId,
        observation: &FrameAckObservation,
    ) -> Result<CompactAckVerdict, FrameError> {
        let mut guard = self.inner.lock().await;
        let verdict = match resolve_stream_observation(&guard.ack_tracker, stream_id, observation) {
            Ok(resolved) => {
                guard.ack_tracker = resolved.next_tracker;
                resolved.verdict
            }
            Err(MeshPoolIssue::UnknownPendingStream) => CompactAckVerdict {
                outcome: DeliveryOutcome::Uncertain,
                retry: RetryDisposition::UnsafeWithoutReconciliation,
                boundary: None,
                anomaly: Some(AckAnomaly::CancelledAfterPossibleSubmission),
            },
            Err(issue) => return Err(FrameError::Pool(issue)),
        };
        let next_pool = release_pool_stream(&guard.pool_state, key, MeshStreamKind::BidirectionalRequest)
            .map_err(FrameError::Pool)?;
        if !next_pool.connections.contains_key(key)
            && let Some(drained) = guard.connections.remove(key)
        {
            drained.close(iroh::endpoint::VarInt::from_u32(hub::POOL_CLOSE_CODE), b"drained-reaped");
        }
        guard.pool_state = next_pool;
        debug_assert!(!guard.ack_tracker.pending.contains_key(&stream_id));
        debug_assert_eq!(key.alpn, MeshAlpn::mesh_pool_v2());
        Ok(verdict)
    }

    async fn release_stream_slot(&self, key: &PoolConnectionKey, kind: MeshStreamKind) -> Result<(), FrameError> {
        let mut guard = self.inner.lock().await;
        let next_pool = release_pool_stream(&guard.pool_state, key, kind).map_err(FrameError::Pool)?;
        if !next_pool.connections.contains_key(key)
            && let Some(drained) = guard.connections.remove(key)
        {
            drained.close(iroh::endpoint::VarInt::from_u32(hub::POOL_CLOSE_CODE), b"drained-reaped");
        }
        guard.pool_state = next_pool;
        Ok(())
    }
}
