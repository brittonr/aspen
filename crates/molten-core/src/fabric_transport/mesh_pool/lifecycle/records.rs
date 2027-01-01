//! Pure pooled-connection lifecycle, generation fencing, and bounded eviction.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PooledConnectionPhase {
    Active,
    Draining,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PooledConnection {
    pub key: PoolConnectionKey,
    pub phase: PooledConnectionPhase,
    pub active_bidi_streams: u32,
    pub active_uni_streams: u32,
    pub opened_at_ms: MeshTickMs,
    pub last_used_ms: MeshTickMs,
}

impl PooledConnection {
    pub const fn is_idle(&self) -> bool {
        self.active_bidi_streams == 0 && self.active_uni_streams == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPoolState {
    pub bounds: MeshPoolBounds,
    pub active_generation: MeshGeneration,
    pub connections: alloc::collections::BTreeMap<PoolConnectionKey, PooledConnection>,
    pub evicted_count: u64,
    pub drained_count: u64,
}

impl MeshPoolState {
    pub const fn new(bounds: MeshPoolBounds, initial_generation: MeshGeneration) -> Self {
        Self {
            bounds,
            active_generation: initial_generation,
            connections: alloc::collections::BTreeMap::new(),
            evicted_count: 0,
            drained_count: 0,
        }
    }

    pub fn connection_count(&self) -> Result<u32, MeshPoolIssue> {
        u32::try_from(self.connections.len()).map_err(|_| MeshPoolIssue::CounterOverflow)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolAcquireRequest {
    pub key: PoolConnectionKey,
    pub now_ms: MeshTickMs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionDisposition {
    Reused,
    Opened,
    OpenedAfterEviction { evicted_key: PoolConnectionKey },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolAcquireOutcome {
    pub next_state: MeshPoolState,
    pub key: PoolConnectionKey,
    pub disposition: ConnectionDisposition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationRotationOutcome {
    pub next_state: MeshPoolState,
    pub closed_idle_keys: Vec<PoolConnectionKey>,
    pub draining_keys: Vec<PoolConnectionKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdleSweepOutcome {
    pub next_state: MeshPoolState,
    pub evicted_keys: Vec<PoolConnectionKey>,
}
