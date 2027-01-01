//! Pure `#![no_std]` laws for `molten-iroh-mesh-pool-v2` (`molten/mesh-pool/2`).
//!
//! Owns connection-pool bounds, stream-multiplexing budgets, generation
//! fencing, compact `(stream_id, sequence, payload_blake3)` ACK uncertainty,
//! sibling-stream cancellation isolation, and unidirectional non-quorum
//! heartbeat enforcement. Owns no sockets, executors, or wall clocks.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod admission;
mod issues;
mod ledger;
mod lifecycle;
mod receipts;
mod types;

pub use admission::*;
pub use issues::*;
pub use ledger::*;
pub use lifecycle::*;
pub use receipts::*;
pub use types::*;

mod constants {
    pub const MESH_POOL_PROFILE_ID: &str = "molten-iroh-mesh-pool-v2";
    pub const MESH_POOL_V2_ALPN: &str = "molten/mesh-pool/2";
    pub const MESH_POOL_SCHEMA: &str = "molten.fabric.transport.mesh-pool.v2";
    pub const LEGACY_ECHO_ALPN: &str = "molten/echo/1";

    pub const MAX_PEER_POOL_CAPACITY: u32 = 1_024;
    pub const MAX_BIDI_STREAMS_PER_CONNECTION: u32 = 256;
    pub const MAX_UNI_STREAMS_PER_CONNECTION: u32 = 64;
    pub const MAX_INFLIGHT_ACK_TRACKER_ENTRIES: u32 = 1_024;
    pub const MAX_MESH_POOL_FRAME_BYTES: u64 = 1_048_576;
    pub const MAX_MESH_POOL_DEADLINE_MS: u64 = 300_000;
}

pub use constants::*;
