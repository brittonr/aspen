//! Per-connection and per-stream bounded concurrent pump for [`IrohPeerMesh`].

// r[impl molten.fabric_transport.bounded_concurrent_ingress]
// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;

const REFUSED_CODE: u32 = 1;

pub(super) async fn serve_connection(incoming: iroh::endpoint::Incoming, ctx: ingress::PumpContext) {
    let Ok(Ok(connection)) = tokio::time::timeout(ctx.io_timeout, incoming).await else {
        ctx.counters.rejected_unadmitted_connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return;
    };
    let remote_id = connection.remote_id();
    if ctx.policy.verify_peer_admitted(remote_id, connection.alpn()).is_err() {
        ctx.counters.rejected_unadmitted_connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        connection.close(iroh::endpoint::VarInt::from_u32(REFUSED_CODE), b"unadmitted-peer");
        return;
    }
    ctx.counters.accepted_connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    debug_assert!(ctx.max_per_peer_inflight > 0);
    debug_assert!(!ctx.io_timeout.is_zero());
    let peer_gate = {
        let mut gates = ctx.peer_gates.lock().await;
        std::sync::Arc::clone(
            gates
                .entry(remote_id)
                .or_insert_with(|| std::sync::Arc::new(tokio::sync::Semaphore::new(ctx.max_per_peer_inflight))),
        )
    };

    let mut stream_tasks = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            bidi = connection.accept_bi() => {
                let Ok((send, receive)) = bidi else { break; };
                let stream_ctx = ctx.clone();
                let gate = std::sync::Arc::clone(&peer_gate);
                let conn_clone = connection.clone();
                stream_tasks.spawn(async move {
                    handle_bidi_stream(conn_clone, send, receive, stream_ctx, gate).await;
                });
            }
            uni = connection.accept_uni() => {
                let Ok(mut receive) = uni else { break; };
                let stream_ctx = ctx.clone();
                stream_tasks.spawn(async move {
                    if let Ok(hb) = read_heartbeat_frame(&mut receive, remote_id, stream_ctx.io_timeout).await {
                        stream_ctx.counters.heartbeats_received.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let mut guard = stream_ctx.received_heartbeats.lock().await;
                        if guard.len() < 1_024 {
                            guard.push(hb);
                        }
                    } else {
                        stream_ctx.counters.streams_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                });
            }
        }
    }
    while stream_tasks.join_next().await.is_some() {}
}

async fn handle_bidi_stream(
    connection: iroh::endpoint::Connection,
    mut send: iroh::endpoint::SendStream,
    mut receive: iroh::endpoint::RecvStream,
    ctx: ingress::PumpContext,
    peer_gate: std::sync::Arc<tokio::sync::Semaphore>,
) {
    let Ok(_global_permit) = std::sync::Arc::clone(&ctx.op_semaphore).try_acquire_owned() else {
        ctx.counters.streams_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _reset = send.reset(iroh::endpoint::VarInt::from_u32(REFUSED_CODE));
        return;
    };
    let Ok(_peer_permit) = peer_gate.try_acquire_owned() else {
        ctx.counters.streams_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _reset = send.reset(iroh::endpoint::VarInt::from_u32(REFUSED_CODE));
        return;
    };
    let remote_id = connection.remote_id();
    if ctx.policy.verify_peer_admitted(remote_id, connection.alpn()).is_err() {
        ctx.counters.streams_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _reset = send.reset(iroh::endpoint::VarInt::from_u32(REFUSED_CODE));
        return;
    }
    let Ok(request) = read_request(&mut receive, ctx.max_frame_bytes, ctx.io_timeout).await else {
        ctx.counters.streams_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return;
    };
    let active_gen = ctx.policy.active_generation().unwrap_or(request.generation);
    if active_gen.get() != request.generation.get() {
        ctx.counters.streams_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _reset = send.reset(iroh::endpoint::VarInt::from_u32(REFUSED_CODE));
        return;
    }
    debug_assert_eq!(active_gen.get(), request.generation.get());
    debug_assert!(!request.payload.is_empty());
    {
        let mut guard = ctx.received_requests.lock().await;
        if guard.len() < 1_024 {
            guard.push(ReceivedRequest {
                remote_id,
                request: request.clone(),
            });
        }
    }
    let Some(ack) = build_ack_with_fault(&request, ctx.fault_mode, ctx.io_timeout).await else {
        return;
    };
    if write_compact_ack(&mut send, &ack, ctx.io_timeout).await.is_ok() {
        ctx.counters.frames_acked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

async fn build_ack_with_fault(
    request: &DecodedRequest,
    fault_mode: FaultMode,
    io_timeout: std::time::Duration,
) -> Option<CompactFrameAck> {
    match fault_mode {
        FaultMode::Normal => Some(CompactFrameAck {
            stream_id: request.stream_id,
            sequence: request.sequence,
            payload_blake3: AckDigest::from_payload(&request.payload),
        }),
        FaultMode::WithholdAck => {
            tokio::time::sleep(io_timeout.saturating_mul(2)).await;
            None
        }
        FaultMode::WrongStreamIdAck => {
            let wrong_raw = request.stream_id.get().saturating_add(1);
            let wrong_stream = MeshStreamId::new(wrong_raw).unwrap_or(request.stream_id);
            Some(CompactFrameAck {
                stream_id: wrong_stream,
                sequence: request.sequence,
                payload_blake3: AckDigest::from_payload(&request.payload),
            })
        }
        FaultMode::CorruptDigestAck => Some(CompactFrameAck {
            stream_id: request.stream_id,
            sequence: request.sequence,
            payload_blake3: AckDigest::from_bytes([0xFFu8; 32]),
        }),
        FaultMode::DelayBeforeAckMs(delay_ms) => {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            Some(CompactFrameAck {
                stream_id: request.stream_id,
                sequence: request.sequence,
                payload_blake3: AckDigest::from_payload(&request.payload),
            })
        }
    }
}
