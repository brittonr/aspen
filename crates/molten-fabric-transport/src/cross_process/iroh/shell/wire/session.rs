use super::*;

/// Fixed byte length of a compact BLAKE3 digest acknowledgement frame (32 bytes).
pub const COMPACT_DIGEST_ACK_BYTES: usize = blake3::OUT_LEN;

/// Resolve a validated [`molten_transport_fabric::transport::MeshRelayPolicy`] into an
/// [`iroh::RelayMode`], failing closed on any empty, malformed, or non-HTTPS self-hosted URL.
pub fn resolve_iroh_relay_mode(
    policy: &molten_transport_fabric::transport::MeshRelayPolicy,
) -> molten_node_host::error::Result<iroh::RelayMode> {
    match policy {
        molten_transport_fabric::transport::MeshRelayPolicy::Disabled => Ok(iroh::RelayMode::Disabled),
        molten_transport_fabric::transport::MeshRelayPolicy::SelfHosted { .. } => {
            let canonical_urls = policy.validate()?;
            let mut relay_urls = Vec::with_capacity(canonical_urls.len());
            for raw in canonical_urls {
                let parsed: iroh::RelayUrl = raw.parse().map_err(error)?;
                if parsed.scheme() != "https" {
                    return Err(molten_node_host::error::Failure::invalid_harness(
                        "self-hosted mesh relay URL must resolve to https scheme",
                    ));
                }
                relay_urls.push(parsed);
            }
            Ok(iroh::RelayMode::custom(relay_urls))
        }
    }
}

/// Compute the 32-byte compact BLAKE3 digest acknowledgement for `payload`.
#[must_use]
pub(crate) fn compute_compact_digest_ack(payload: &[u8]) -> [u8; COMPACT_DIGEST_ACK_BYTES] {
    *blake3::hash(payload).as_bytes()
}

/// Verify a compact BLAKE3 digest acknowledgement in constant time.
pub(crate) fn verify_compact_digest_ack(payload: &[u8], ack: &[u8]) -> molten_node_host::error::Result<()> {
    let ack_bytes: [u8; COMPACT_DIGEST_ACK_BYTES] = ack.try_into().map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("cross-process acknowledgement digest length mismatch")
    })?;
    let expected = blake3::hash(payload);
    if expected != blake3::Hash::from_bytes(ack_bytes) {
        return Err(molten_node_host::error::Failure::invalid_harness("cross-process acknowledgement digest mismatch"));
    }
    Ok(())
}

#[cfg(any(test, feature = "test-fixtures"))]
pub(in crate::cross_process::quic) async fn bind_explicit_endpoint(
    bind_addr: std::net::SocketAddr,
    capability: EndpointCapability,
    alpn: &[u8],
) -> molten_node_host::error::Result<iroh::Endpoint> {
    bind_explicit_endpoint_with_relay(
        bind_addr,
        capability,
        alpn,
        &molten_transport_fabric::transport::MeshRelayPolicy::Disabled,
    )
    .await
}

pub(in crate::cross_process::quic) async fn bind_explicit_endpoint_with_relay(
    bind_addr: std::net::SocketAddr,
    capability: EndpointCapability,
    alpn: &[u8],
    relay_policy: &molten_transport_fabric::transport::MeshRelayPolicy,
) -> molten_node_host::error::Result<iroh::Endpoint> {
    let relay_mode = resolve_iroh_relay_mode(relay_policy)?;
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(relay_mode)
        // Explicit binds (loopback or one admitted unicast IP) never request router port mappings.
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(bind_addr)
        .map_err(error)?
        .secret_key(capability.secret_key)
        .alpns(vec![alpn.to_vec()])
        .bind()
        .await
        .map_err(error)
}

pub(crate) async fn write_bounded_frame(
    send: &mut iroh::endpoint::SendStream,
    payload: &[u8],
    max_frame_bytes: u64,
    timeout: std::time::Duration,
) -> molten_node_host::error::Result<()> {
    let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("cross-process payload size does not fit u64")
    })?;
    if payload_bytes == 0 || payload_bytes > max_frame_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("cross-process outbound frame exceeds bound"));
    }
    let prefix = payload_bytes.to_be_bytes();
    tokio::time::timeout(timeout, send.write_all(&prefix))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process frame prefix write timed out"))?
        .map_err(error)?;
    tokio::time::timeout(timeout, send.write_all(payload))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process frame payload write timed out"))?
        .map_err(error)?;
    send.finish().map_err(error)
}

pub(crate) async fn read_bounded_frame(
    receive: &mut iroh::endpoint::RecvStream,
    max_frame_bytes: u64,
    timeout: std::time::Duration,
) -> molten_node_host::error::Result<Vec<u8>> {
    let mut prefix = [0_u8; CROSS_PROCESS_FRAME_PREFIX_BYTES];
    tokio::time::timeout(timeout, receive.read_exact(&mut prefix))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process frame prefix read timed out"))?
        .map_err(error)?;
    let payload_bytes = u64::from_be_bytes(prefix);
    if payload_bytes == 0 || payload_bytes > max_frame_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("cross-process inbound frame exceeds bound"));
    }
    let payload_len = usize::try_from(payload_bytes).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("cross-process frame size does not fit usize")
    })?;
    let mut payload = vec![0_u8; payload_len];
    tokio::time::timeout(timeout, receive.read_exact(&mut payload))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process frame payload read timed out"))?
        .map_err(error)?;
    let trailing = tokio::time::timeout(timeout, receive.read_to_end(0))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process frame terminal read timed out"))?
        .map_err(error)?;
    if !trailing.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("cross-process frame has trailing bytes"));
    }
    debug_assert_eq!(payload.len(), payload_len);
    debug_assert!(payload_bytes <= max_frame_bytes);
    Ok(payload)
}

pub(in crate::cross_process::quic) struct SessionCloseInput<'a> {
    pub(in crate::cross_process::quic) session: CrossProcessSessionState,
    pub(in crate::cross_process::quic) role: EndpointParticipantRole,
    pub(in crate::cross_process::quic) descriptor_ref: &'a str,
    pub(in crate::cross_process::quic) session_ref: &'a str,
    pub(in crate::cross_process::quic) request_ref: &'a str,
    pub(in crate::cross_process::quic) remote_transport_identity_ref: &'a str,
    pub(in crate::cross_process::quic) frame: NetworkFrame,
}
