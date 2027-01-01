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

/// Borrowed request frame header + payload passed to [`super::write_request`].
#[derive(Debug, Clone, Copy)]
pub struct RequestFrame<'a> {
    pub stream_id: MeshStreamId,
    pub sequence: MeshFrameSequence,
    pub generation: MeshGeneration,
    pub payload: &'a [u8],
}
