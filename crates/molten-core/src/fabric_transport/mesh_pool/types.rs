//! Bounded non-zero newtypes for `molten-iroh-mesh-pool-v2`.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const BLAKE3_DIGEST_BYTES: usize = 32;
const BLAKE3_PREFIX: &str = "blake3:";

mod budgets {
    use super::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct PeerPoolCapacity(core::num::NonZeroU32);

    impl PeerPoolCapacity {
        pub fn new(max_connections: u32) -> Result<Self, MeshPoolIssue> {
            Ok(Self(bounded_non_zero_u32(LimitKind::PeerPool, max_connections)?))
        }

        pub const fn get(self) -> u32 {
            self.0.get()
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct BidiStreamLimit(core::num::NonZeroU32);

    impl BidiStreamLimit {
        pub fn new(max_streams: u32) -> Result<Self, MeshPoolIssue> {
            Ok(Self(bounded_non_zero_u32(LimitKind::BidiStreams, max_streams)?))
        }

        pub const fn get(self) -> u32 {
            self.0.get()
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct UniStreamLimit(core::num::NonZeroU32);

    impl UniStreamLimit {
        pub fn new(max_streams: u32) -> Result<Self, MeshPoolIssue> {
            Ok(Self(bounded_non_zero_u32(LimitKind::UniStreams, max_streams)?))
        }

        pub const fn get(self) -> u32 {
            self.0.get()
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct InflightFrameLimit(core::num::NonZeroU32);

    impl InflightFrameLimit {
        pub fn new(max_frames: u32) -> Result<Self, MeshPoolIssue> {
            Ok(Self(bounded_non_zero_u32(LimitKind::InflightFrames, max_frames)?))
        }

        pub const fn get(self) -> u32 {
            self.0.get()
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct StreamBudget {
        pub max_bidi_streams: BidiStreamLimit,
        pub max_uni_streams: UniStreamLimit,
        pub max_inflight_frames: InflightFrameLimit,
    }

    impl StreamBudget {
        pub fn total_streams_per_connection(self) -> Result<u64, MeshPoolIssue> {
            u64::from(self.max_bidi_streams.get())
                .checked_add(u64::from(self.max_uni_streams.get()))
                .ok_or(MeshPoolIssue::CounterOverflow)
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshGeneration(core::num::NonZeroU64);

impl MeshGeneration {
    pub fn new(generation: u64) -> Result<Self, MeshPoolIssue> {
        core::num::NonZeroU64::new(generation).map(Self).ok_or(MeshPoolIssue::ZeroBound("generation"))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshStreamId(core::num::NonZeroU64);

impl MeshStreamId {
    pub fn new(stream_id: u64) -> Result<Self, MeshPoolIssue> {
        core::num::NonZeroU64::new(stream_id).map(Self).ok_or(MeshPoolIssue::ZeroBound("stream-id"))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshFrameSequence(u64);

impl MeshFrameSequence {
    pub const fn new(sequence: u64) -> Self {
        Self(sequence)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshFrameBytes(core::num::NonZeroU64);

impl MeshFrameBytes {
    pub fn new(frame_bytes: u64) -> Result<Self, MeshPoolIssue> {
        let non_zero = core::num::NonZeroU64::new(frame_bytes).ok_or(MeshPoolIssue::ZeroBound("max-frame-bytes"))?;
        if non_zero.get() > MAX_MESH_POOL_FRAME_BYTES {
            return Err(MeshPoolIssue::BoundExceeded {
                field: "max-frame-bytes",
                actual: non_zero.get(),
                maximum: MAX_MESH_POOL_FRAME_BYTES,
            });
        }
        Ok(Self(non_zero))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshDurationMs(core::num::NonZeroU64);

impl MeshDurationMs {
    pub fn new(duration_ms: u64) -> Result<Self, MeshPoolIssue> {
        let non_zero = core::num::NonZeroU64::new(duration_ms).ok_or(MeshPoolIssue::ZeroBound("duration-ms"))?;
        if non_zero.get() > MAX_MESH_POOL_DEADLINE_MS {
            return Err(MeshPoolIssue::BoundExceeded {
                field: "duration-ms",
                actual: non_zero.get(),
                maximum: MAX_MESH_POOL_DEADLINE_MS,
            });
        }
        Ok(Self(non_zero))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshTickMs(u64);

impl MeshTickMs {
    pub const fn new(tick_ms: u64) -> Self {
        Self(tick_ms)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AckDigest([u8; BLAKE3_DIGEST_BYTES]);

impl AckDigest {
    pub fn from_payload(payload: &[u8]) -> Self {
        Self(*blake3::hash(payload).as_bytes())
    }

    pub const fn from_bytes(bytes: [u8; BLAKE3_DIGEST_BYTES]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; BLAKE3_DIGEST_BYTES] {
        &self.0
    }

    pub fn to_blake3_ref(&self) -> String {
        let hash = blake3::Hash::from_bytes(self.0);
        format!("{BLAKE3_PREFIX}{}", hash.to_hex())
    }

    pub fn from_blake3_ref(reference: &str) -> Result<Self, MeshPoolIssue> {
        if !crate::shared::is_canonical_blake3_ref(reference) {
            return Err(MeshPoolIssue::InvalidDigest);
        }
        let hex = reference.strip_prefix(BLAKE3_PREFIX).ok_or(MeshPoolIssue::InvalidDigest)?;
        let hash = blake3::Hash::from_hex(hex).map_err(|_| MeshPoolIssue::InvalidDigest)?;
        Ok(Self(*hash.as_bytes()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshEndpointId(String);

impl MeshEndpointId {
    pub fn new(value: &str) -> Result<Self, MeshPoolIssue> {
        if !is_bounded_ascii_graphic(value) {
            return Err(MeshPoolIssue::InvalidIdentifier("endpoint-id"));
        }
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshAlpn(String);

impl MeshAlpn {
    pub fn new(value: &str) -> Result<Self, MeshPoolIssue> {
        if !is_bounded_ascii_graphic(value) {
            return Err(MeshPoolIssue::InvalidIdentifier("alpn"));
        }
        Ok(Self(value.to_string()))
    }

    pub fn mesh_pool_v2() -> Self {
        Self(MESH_POOL_V2_ALPN.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_mesh_pool_v2(&self) -> bool {
        self.0 == MESH_POOL_V2_ALPN
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PoolConnectionKey {
    pub endpoint_id: MeshEndpointId,
    pub alpn: MeshAlpn,
    pub generation: MeshGeneration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshPoolBounds {
    pub capacity: PeerPoolCapacity,
    pub stream_budget: StreamBudget,
    pub max_frame_bytes: MeshFrameBytes,
    pub idle_timeout_ms: MeshDurationMs,
    pub total_timeout_ms: MeshDurationMs,
}

#[octet::sealed_enum]
#[derive(Clone, Copy)]
enum LimitKind {
    PeerPool,
    BidiStreams,
    UniStreams,
    InflightFrames,
}

fn bounded_non_zero_u32(kind: LimitKind, value: u32) -> Result<core::num::NonZeroU32, MeshPoolIssue> {
    let (field, maximum) = match kind {
        LimitKind::PeerPool => ("peer-pool-capacity", MAX_PEER_POOL_CAPACITY),
        LimitKind::BidiStreams => ("max-bidi-streams", MAX_BIDI_STREAMS_PER_CONNECTION),
        LimitKind::UniStreams => ("max-uni-streams", MAX_UNI_STREAMS_PER_CONNECTION),
        LimitKind::InflightFrames => ("max-inflight-frames", MAX_INFLIGHT_ACK_TRACKER_ENTRIES),
    };
    let non_zero = core::num::NonZeroU32::new(value).ok_or(MeshPoolIssue::ZeroBound(field))?;
    if non_zero.get() > maximum {
        return Err(MeshPoolIssue::BoundExceeded {
            field,
            actual: u64::from(non_zero.get()),
            maximum: u64::from(maximum),
        });
    }
    Ok(non_zero)
}

fn is_bounded_ascii_graphic(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= crate::fabric_transport::MAX_TRANSPORT_TEXT_BYTES
        && value.bytes().all(|byte| byte.is_ascii_graphic())
}

pub use budgets::*;
