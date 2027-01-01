//! Canonical wire codecs, 0-RTT stream denial, and typed errors for `molten/mesh-pool/2`.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]
// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

/// Request header size: `stream_id(8) + sequence(8) + generation(8) + payload_len(4)`.
pub const REQUEST_HEADER_BYTES: usize = 28;
/// Compact ACK wire size: `stream_id(8) + sequence(8) + payload_blake3(32)`.
pub const COMPACT_ACK_BYTES: usize = 48;
/// Unidirectional heartbeat wire size: `generation(8) + sequence(8) + sent_at_ms(8)`.
pub const HEARTBEAT_BYTES: usize = 24;

/// Typed error surface for `IrohPeerMesh`, bounded ingress, and `EncryptedSignedHintLookup`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FrameError {
    Pool(MeshPoolIssue),
    Relay(MeshRelayIssue),
    PeerNotAdmitted,
    DecryptionFailed,
    EndpointBindFailed(String),
    TransportIo(String),
    Timeout(&'static str),
    Malformed(&'static str),
    Saturated,
    LockPoisoned(&'static str),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pool(issue) => write!(formatter, "pool policy violation: {}", issue.code()),
            Self::Relay(issue) => write!(formatter, "relay policy violation: {}", issue.code()),
            Self::PeerNotAdmitted => write!(formatter, "remote peer is not admitted on molten/mesh-pool/2"),
            Self::DecryptionFailed => write!(formatter, "encrypted hint failed scope-key decryption"),
            Self::EndpointBindFailed(detail) => write!(formatter, "endpoint bind failed: {detail}"),
            Self::TransportIo(detail) => write!(formatter, "transport I/O error: {detail}"),
            Self::Timeout(stage) => write!(formatter, "transport timeout during {stage}"),
            Self::Malformed(detail) => write!(formatter, "malformed frame: {detail}"),
            Self::Saturated => write!(formatter, "bounded ingress concurrency limit reached"),
            Self::LockPoisoned(name) => write!(formatter, "internal lock poisoned: {name}"),
        }
    }
}

impl std::error::Error for FrameError {}

/// Decoded bidirectional request frame on `molten/mesh-pool/2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRequest {
    pub stream_id: MeshStreamId,
    pub sequence: MeshFrameSequence,
    pub generation: MeshGeneration,
    pub payload: Vec<u8>,
}

/// Borrowed request frame header + payload passed to [`write_request`].
#[derive(Debug, Clone, Copy)]
pub struct RequestFrame<'a> {
    pub stream_id: MeshStreamId,
    pub sequence: MeshFrameSequence,
    pub generation: MeshGeneration,
    pub payload: &'a [u8],
}

/// Denies 0-RTT early data on an accepted QUIC `RecvStream` fail-closed.
pub fn reject_zero_rtt_stream(receive: &iroh::endpoint::RecvStream) -> Result<(), FrameError> {
    if receive.is_0rtt() {
        return Err(FrameError::Pool(MeshPoolIssue::EarlyDataDenied));
    }
    Ok(())
}

/// Encodes and writes a bounded request frame over a bidirectional `SendStream`.
pub async fn write_request(
    send: &mut iroh::endpoint::SendStream,
    frame: RequestFrame<'_>,
    io_timeout: std::time::Duration,
) -> Result<(), FrameError> {
    let payload_len = u32::try_from(frame.payload.len()).map_err(|_| FrameError::Malformed("payload-len-u32"))?;
    let mut header = [0u8; REQUEST_HEADER_BYTES];
    header[0..8].copy_from_slice(&frame.stream_id.get().to_le_bytes());
    header[8..16].copy_from_slice(&frame.sequence.get().to_le_bytes());
    header[16..24].copy_from_slice(&frame.generation.get().to_le_bytes());
    header[24..28].copy_from_slice(&payload_len.to_le_bytes());
    tokio::time::timeout(io_timeout, async {
        send.write_all(&header).await.map_err(|err| FrameError::TransportIo(err.to_string()))?;
        send.write_all(frame.payload).await.map_err(|err| FrameError::TransportIo(err.to_string()))?;
        send.finish().map_err(|err| FrameError::TransportIo(err.to_string()))
    })
    .await
    .map_err(|_| FrameError::Timeout("request-write"))?
}

/// Reads and validates a bounded request frame from a bidirectional `RecvStream`, denying 0-RTT.
pub async fn read_request(
    receive: &mut iroh::endpoint::RecvStream,
    max_frame_bytes: u64,
    io_timeout: std::time::Duration,
) -> Result<DecodedRequest, FrameError> {
    reject_zero_rtt_stream(receive)?;
    let mut header = [0u8; REQUEST_HEADER_BYTES];
    tokio::time::timeout(io_timeout, receive.read_exact(&mut header))
        .await
        .map_err(|_| FrameError::Timeout("request-header-read"))?
        .map_err(|err| FrameError::TransportIo(err.to_string()))?;

    let stream_id = MeshStreamId::new(take_u64_le(&header, 0)?).map_err(FrameError::Pool)?;
    let sequence = MeshFrameSequence::new(take_u64_le(&header, 8)?);
    let generation = MeshGeneration::new(take_u64_le(&header, 16)?).map_err(FrameError::Pool)?;
    let raw_len = take_u32_le(&header, 24)?;
    let len_u64 = u64::from(raw_len);
    if len_u64 == 0 || len_u64 > max_frame_bytes {
        return Err(FrameError::Pool(MeshPoolIssue::BoundExceeded {
            field: "frame-bytes",
            actual: len_u64,
            maximum: max_frame_bytes,
        }));
    }
    let payload_len = usize::try_from(raw_len).map_err(|_| FrameError::Malformed("payload-len-usize"))?;
    let mut payload = vec![0u8; payload_len];
    tokio::time::timeout(io_timeout, receive.read_exact(&mut payload))
        .await
        .map_err(|_| FrameError::Timeout("request-payload-read"))?
        .map_err(|err| FrameError::TransportIo(err.to_string()))?;
    Ok(DecodedRequest {
        stream_id,
        sequence,
        generation,
        payload,
    })
}

/// Encodes and writes a compact 48-byte `(stream_id, sequence, payload_blake3)` ACK.
pub async fn write_compact_ack(
    send: &mut iroh::endpoint::SendStream,
    ack: &CompactFrameAck,
    io_timeout: std::time::Duration,
) -> Result<(), FrameError> {
    let mut bytes = [0u8; COMPACT_ACK_BYTES];
    bytes[0..8].copy_from_slice(&ack.stream_id.get().to_le_bytes());
    bytes[8..16].copy_from_slice(&ack.sequence.get().to_le_bytes());
    bytes[16..48].copy_from_slice(ack.payload_blake3.as_bytes());
    tokio::time::timeout(io_timeout, async {
        send.write_all(&bytes).await.map_err(|err| FrameError::TransportIo(err.to_string()))?;
        send.finish().map_err(|err| FrameError::TransportIo(err.to_string()))
    })
    .await
    .map_err(|_| FrameError::Timeout("ack-write"))?
}

/// Reads a compact 48-byte `(stream_id, sequence, payload_blake3)` ACK, denying 0-RTT.
pub async fn read_compact_ack(
    receive: &mut iroh::endpoint::RecvStream,
    io_timeout: std::time::Duration,
) -> Result<CompactFrameAck, FrameError> {
    reject_zero_rtt_stream(receive)?;
    let mut bytes = [0u8; COMPACT_ACK_BYTES];
    tokio::time::timeout(io_timeout, receive.read_exact(&mut bytes))
        .await
        .map_err(|_| FrameError::Timeout("ack-read"))?
        .map_err(|err| FrameError::TransportIo(err.to_string()))?;
    let stream_id = MeshStreamId::new(take_u64_le(&bytes, 0)?).map_err(FrameError::Pool)?;
    let sequence = MeshFrameSequence::new(take_u64_le(&bytes, 8)?);
    let digest_slice = bytes.get(16..48).ok_or(FrameError::Malformed("ack-digest"))?;
    let digest_bytes: [u8; 32] = digest_slice.try_into().map_err(|_| FrameError::Malformed("ack-digest"))?;
    Ok(CompactFrameAck {
        stream_id,
        sequence,
        payload_blake3: AckDigest::from_bytes(digest_bytes),
    })
}

/// Writes an advisory unidirectional heartbeat liveness frame.
pub async fn write_heartbeat_frame(
    send: &mut iroh::endpoint::SendStream,
    generation: MeshGeneration,
    sequence: MeshFrameSequence,
    sent_at_ms: MeshTickMs,
    io_timeout: std::time::Duration,
) -> Result<(), FrameError> {
    let mut bytes = [0u8; HEARTBEAT_BYTES];
    bytes[0..8].copy_from_slice(&generation.get().to_le_bytes());
    bytes[8..16].copy_from_slice(&sequence.get().to_le_bytes());
    bytes[16..24].copy_from_slice(&sent_at_ms.get().to_le_bytes());
    tokio::time::timeout(io_timeout, async {
        send.write_all(&bytes).await.map_err(|err| FrameError::TransportIo(err.to_string()))?;
        send.finish().map_err(|err| FrameError::TransportIo(err.to_string()))
    })
    .await
    .map_err(|_| FrameError::Timeout("heartbeat-write"))?
}

/// Reads an advisory unidirectional heartbeat frame, denying 0-RTT.
pub async fn read_heartbeat_frame(
    receive: &mut iroh::endpoint::RecvStream,
    sender_endpoint: iroh::EndpointId,
    io_timeout: std::time::Duration,
) -> Result<HeartbeatLivenessFrame, FrameError> {
    reject_zero_rtt_stream(receive)?;
    let mut bytes = [0u8; HEARTBEAT_BYTES];
    tokio::time::timeout(io_timeout, receive.read_exact(&mut bytes))
        .await
        .map_err(|_| FrameError::Timeout("heartbeat-read"))?
        .map_err(|err| FrameError::TransportIo(err.to_string()))?;
    let sender = MeshEndpointId::new(&format!("iroh:{sender_endpoint}")).map_err(FrameError::Pool)?;
    let generation = MeshGeneration::new(take_u64_le(&bytes, 0)?).map_err(FrameError::Pool)?;
    let sequence = MeshFrameSequence::new(take_u64_le(&bytes, 8)?);
    let sent_at_ms = MeshTickMs::new(take_u64_le(&bytes, 16)?);
    Ok(HeartbeatLivenessFrame {
        sender,
        generation,
        sequence,
        sent_at_ms,
    })
}

fn take_u64_le(buf: &[u8], offset: usize) -> Result<u64, FrameError> {
    let end = offset.checked_add(8).ok_or(FrameError::Malformed("u64-offset"))?;
    let slice = buf.get(offset..end).ok_or(FrameError::Malformed("u64-slice"))?;
    let arr: [u8; 8] = slice.try_into().map_err(|_| FrameError::Malformed("u64-bytes"))?;
    Ok(u64::from_le_bytes(arr))
}

fn take_u32_le(buf: &[u8], offset: usize) -> Result<u32, FrameError> {
    let end = offset.checked_add(4).ok_or(FrameError::Malformed("u32-offset"))?;
    let slice = buf.get(offset..end).ok_or(FrameError::Malformed("u32-slice"))?;
    let arr: [u8; 4] = slice.try_into().map_err(|_| FrameError::Malformed("u32-bytes"))?;
    Ok(u32::from_le_bytes(arr))
}
