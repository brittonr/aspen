//! Committed coordination state: one ordered map per primitive, the fencing-token counter, and the
//! committed coordination time.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoordinationState {
    pub locks: alloc::collections::BTreeMap<String, LockState>,
    pub queues: alloc::collections::BTreeMap<String, Vec<String>>,
    pub semaphores: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
    pub rates: alloc::collections::BTreeMap<String, u64>,
    pub elections: alloc::collections::BTreeMap<String, ElectionState>,
    pub barriers: alloc::collections::BTreeMap<String, BarrierState>,
    pub registry: alloc::collections::BTreeMap<String, RegistryEntry>,
    pub next_fencing_token: u64,
    /// Time basis every committed clock sample must come from; bound when the runtime is built.
    pub time_basis_ref: String,
    /// Clock sample (ticks of `time_basis_ref`) recorded by the last committed mutation. Samples
    /// may never regress below it.
    pub time_ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockState {
    pub owner: String,
    pub token: u64,
    /// `token_ref` of the issued fencing token, which is bound to the lock's control-plane commit
    /// receipt.
    pub token_ref: String,
    pub lease_epoch: u64,
    /// Coordination clock tick at which the lease becomes expirable through
    /// [`OP_EXPIRE`](crate::vocab::OP_EXPIRE).
    pub lease_expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElectionState {
    pub leader: String,
    pub token: u64,
    /// `token_ref` of the issued fencing token, which is bound to the election's control-plane
    /// commit receipt.
    pub token_ref: String,
    /// Coordination clock tick at which the leader term becomes expirable through
    /// [`OP_EXPIRE`](crate::vocab::OP_EXPIRE).
    pub lease_expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarrierState {
    pub participants: alloc::collections::BTreeSet<String>,
    pub required: u64,
    pub is_released: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    pub endpoint_ref: String,
    pub evidence_ref: String,
}

/// A fencing-token grant prepared by a pure transition core. The token itself, and the lock or
/// election entry carrying its `token_ref`, exist only after the control plane commits the
/// transition, because the token binds that commit receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinationTokenClaim {
    pub service: String,
    pub key: String,
    pub owner: String,
    pub token: u64,
    pub lease_epoch: u64,
    pub lease_expires_at: u64,
}
