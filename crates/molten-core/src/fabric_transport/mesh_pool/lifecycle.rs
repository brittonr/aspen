//! Pure pooled-connection lifecycle, generation fencing, and bounded eviction.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;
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

/// Reuses the single active connection for `(EndpointId, Alpn, Generation)`, or
/// opens a new one within bounded capacity (deterministically evicting the
/// oldest idle connection if full, never evicting busy connections).
pub fn acquire_pooled_connection(
    state: &MeshPoolState,
    request: &PoolAcquireRequest,
) -> Result<PoolAcquireOutcome, MeshPoolIssue> {
    if !request.key.alpn.is_mesh_pool_v2() {
        return Err(MeshPoolIssue::MixedProfileRejected);
    }
    if request.key.generation != state.active_generation {
        return Err(MeshPoolIssue::StaleGeneration {
            active: state.active_generation.get(),
            observed: request.key.generation.get(),
        });
    }
    let mut next_state = state.clone();
    if let Some(existing) = next_state.connections.get_mut(&request.key) {
        return match existing.phase {
            PooledConnectionPhase::Active => {
                existing.last_used_ms = request.now_ms;
                Ok(PoolAcquireOutcome {
                    next_state,
                    key: request.key.clone(),
                    disposition: ConnectionDisposition::Reused,
                })
            }
            PooledConnectionPhase::Draining => Err(MeshPoolIssue::ConnectionDraining),
        };
    }
    let current_count = next_state.connection_count()?;
    let disposition = if current_count >= next_state.bounds.capacity.get() {
        let evicted_key = oldest_idle_key(&next_state.connections).ok_or(MeshPoolIssue::PoolCapacityExhausted)?;
        next_state.connections.remove(&evicted_key);
        next_state.evicted_count = next_state.evicted_count.checked_add(1).ok_or(MeshPoolIssue::CounterOverflow)?;
        ConnectionDisposition::OpenedAfterEviction { evicted_key }
    } else {
        ConnectionDisposition::Opened
    };
    insert_new_connection(&mut next_state, request);
    Ok(PoolAcquireOutcome {
        next_state,
        key: request.key.clone(),
        disposition,
    })
}

/// Rotates the active pool generation strictly forward, immediately closing
/// idle connections from prior generations and marking busy prior-generation
/// connections as `Draining`.
pub fn rotate_pool_generation(
    state: &MeshPoolState,
    next_generation: MeshGeneration,
) -> Result<GenerationRotationOutcome, MeshPoolIssue> {
    if next_generation <= state.active_generation {
        return Err(MeshPoolIssue::GenerationDidNotAdvance {
            active: state.active_generation.get(),
            proposed: next_generation.get(),
        });
    }
    let closed_idle_keys = state
        .connections
        .iter()
        .filter(|(_, conn)| conn.is_idle())
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    let draining_keys = state
        .connections
        .iter()
        .filter(|(_, conn)| !conn.is_idle())
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    let closed_count = u64::try_from(closed_idle_keys.len()).map_err(|_| MeshPoolIssue::CounterOverflow)?;
    let mut next_state = state.clone();
    next_state.active_generation = next_generation;
    for key in &closed_idle_keys {
        next_state.connections.remove(key);
    }
    for key in &draining_keys {
        if let Some(entry) = next_state.connections.get_mut(key) {
            entry.phase = PooledConnectionPhase::Draining;
        }
    }
    next_state.drained_count =
        next_state.drained_count.checked_add(closed_count).ok_or(MeshPoolIssue::CounterOverflow)?;
    Ok(GenerationRotationOutcome {
        next_state,
        closed_idle_keys,
        draining_keys,
    })
}

/// Reserves one multiplexed stream slot on an active current-generation
/// connection, enforcing separate bidirectional and unidirectional budgets.
pub fn reserve_pool_stream(
    state: &MeshPoolState,
    key: &PoolConnectionKey,
    kind: MeshStreamKind,
    now_ms: MeshTickMs,
) -> Result<MeshPoolState, MeshPoolIssue> {
    if key.generation != state.active_generation {
        return Err(MeshPoolIssue::StaleGeneration {
            active: state.active_generation.get(),
            observed: key.generation.get(),
        });
    }
    let mut next_state = state.clone();
    let budget = next_state.bounds.stream_budget;
    let conn = next_state.connections.get_mut(key).ok_or(MeshPoolIssue::UnknownConnection)?;
    match conn.phase {
        PooledConnectionPhase::Draining => return Err(MeshPoolIssue::ConnectionDraining),
        PooledConnectionPhase::Active => {}
    }
    match kind {
        MeshStreamKind::BidirectionalRequest => {
            if conn.active_bidi_streams >= budget.max_bidi_streams.get() {
                return Err(MeshPoolIssue::StreamBudgetExhausted(kind));
            }
            conn.active_bidi_streams = conn.active_bidi_streams.checked_add(1).ok_or(MeshPoolIssue::CounterOverflow)?;
        }
        MeshStreamKind::UnidirectionalHeartbeat => {
            if conn.active_uni_streams >= budget.max_uni_streams.get() {
                return Err(MeshPoolIssue::StreamBudgetExhausted(kind));
            }
            conn.active_uni_streams = conn.active_uni_streams.checked_add(1).ok_or(MeshPoolIssue::CounterOverflow)?;
        }
    }
    conn.last_used_ms = now_ms;
    Ok(next_state)
}

/// Releases one stream slot and reaps any draining connection whose final
/// active stream has completed.
pub fn release_pool_stream(
    state: &MeshPoolState,
    key: &PoolConnectionKey,
    kind: MeshStreamKind,
) -> Result<MeshPoolState, MeshPoolIssue> {
    let mut next_state = state.clone();
    let should_reap = {
        let conn = next_state.connections.get_mut(key).ok_or(MeshPoolIssue::UnknownConnection)?;
        match kind {
            MeshStreamKind::BidirectionalRequest => {
                conn.active_bidi_streams =
                    conn.active_bidi_streams.checked_sub(1).ok_or(MeshPoolIssue::StreamCountUnderflow(kind))?;
            }
            MeshStreamKind::UnidirectionalHeartbeat => {
                conn.active_uni_streams =
                    conn.active_uni_streams.checked_sub(1).ok_or(MeshPoolIssue::StreamCountUnderflow(kind))?;
            }
        }
        matches!(conn.phase, PooledConnectionPhase::Draining) && conn.is_idle()
    };
    if should_reap {
        next_state.connections.remove(key);
        next_state.drained_count = next_state.drained_count.checked_add(1).ok_or(MeshPoolIssue::CounterOverflow)?;
    }
    Ok(next_state)
}

/// Evicts idle connections whose elapsed idle duration meets or exceeds the
/// configured idle timeout, preserving busy connections.
pub fn evict_expired_idle_connections(
    state: &MeshPoolState,
    now_ms: MeshTickMs,
) -> Result<IdleSweepOutcome, MeshPoolIssue> {
    let idle_limit = state.bounds.idle_timeout_ms.get();
    let mut next_state = state.clone();
    let expired = next_state
        .connections
        .iter()
        .filter(|(_, conn)| conn.is_idle() && now_ms.get().saturating_sub(conn.last_used_ms.get()) >= idle_limit)
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    for key in &expired {
        next_state.connections.remove(key);
        next_state.evicted_count = next_state.evicted_count.checked_add(1).ok_or(MeshPoolIssue::CounterOverflow)?;
    }
    Ok(IdleSweepOutcome {
        next_state,
        evicted_keys: expired,
    })
}

fn insert_new_connection(state: &mut MeshPoolState, request: &PoolAcquireRequest) {
    state.connections.insert(request.key.clone(), PooledConnection {
        key: request.key.clone(),
        phase: PooledConnectionPhase::Active,
        active_bidi_streams: 0,
        active_uni_streams: 0,
        opened_at_ms: request.now_ms,
        last_used_ms: request.now_ms,
    });
}

fn oldest_idle_key(
    connections: &alloc::collections::BTreeMap<PoolConnectionKey, PooledConnection>,
) -> Option<PoolConnectionKey> {
    connections
        .iter()
        .filter(|(_, conn)| conn.is_idle())
        .min_by_key(|(key, conn)| (conn.last_used_ms, *key))
        .map(|(key, _)| key.clone())
}
