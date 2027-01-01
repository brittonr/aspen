//! Pure durable-state port contracts and deterministic transition laws.
//!
//! This module owns no filesystem, Redb, clock, process, or network effects.
//! Adapter shells persist only transitions admitted by these functions.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub mod cache;
pub mod ownership;

mod contents;
mod contract;
mod laws;
mod operations;
mod storagefault;

pub use contents::*;
pub use contract::*;
pub use laws::*;
pub use operations::*;
pub use storagefault::*;

mod schemas {
    pub const DURABLE_STATE_PROFILE_SCHEMA: &str = "molten.fabric.durability.profile.v1";
    pub const DURABLE_STATE_NAMESPACE_SCHEMA: &str = "molten.fabric.durability.namespace.v1";
    pub const DURABLE_STATE_OPERATION_SCHEMA: &str = "molten.fabric.durability.operation.v1";
    pub const DURABLE_STATE_OUTCOME_SCHEMA: &str = "molten.fabric.durability.outcome.v1";
    pub const DURABLE_STATE_SNAPSHOT_SCHEMA: &str = "molten.fabric.durability.snapshot.v1";
    pub const DURABLE_STATE_EFFECT_SCHEMA: &str = "molten.fabric.durability.effect-transaction.v1";
    pub const DURABLE_STATE_RECOVERY_SCHEMA: &str = "molten.fabric.durability.recovery.v1";

    pub const MAX_DURABILITY_COLLECTION_ITEMS: usize = 4_096;
    pub const MAX_DURABILITY_TEXT_BYTES: usize = 256;
}
const ADJACENT_PAIR_WIDTH: usize = 2;
const REQUIRED_DURABILITY_NON_CLAIM_COUNT: usize = 8;
mod claims {
    use super::*;
    pub const REQUIRED_DURABILITY_NON_CLAIMS: [DurabilityNonClaim; REQUIRED_DURABILITY_NON_CLAIM_COUNT] = [
        DurabilityNonClaim::NoReplication,
        DurabilityNonClaim::NoConsensus,
        DurabilityNonClaim::NoDistributedTransaction,
        DurabilityNonClaim::NoLinearizability,
        DurabilityNonClaim::NoRemotePersistence,
        DurabilityNonClaim::NoExtensionCorrectness,
        DurabilityNonClaim::NoRecoveryCorrectness,
        DurabilityNonClaim::NoDeletionAuthority,
    ];
}

#[cfg(test)]
mod tests;

pub use claims::*;
pub use schemas::*;
