//! Pure Aspen-owned Mantle GC coordination (`MantleGcLease`, `MantleGcPlan`, fail-closed
//! `evaluate_gc_plan_safety`) and fleet-wide Flake-Replay / Debug-Snapshot index
//! (`FlakeReplayRecord`, `FlakeReplayIndex`).
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

#[path = "replay/bundle.rs"]
mod bundle;
#[path = "replay/catalog.rs"]
mod catalog;
mod checks;
mod faults;
mod guard;
#[path = "replay/hashing.rs"]
mod hashing;
#[path = "wire/pack.rs"]
mod pack;
mod policy;
#[cfg(test)]
mod tests;
#[path = "wire/envelope.rs"]
mod wire;

mod exports {
    pub use super::bundle::*;
    pub use super::catalog::*;
    pub use super::checks::*;
    pub use super::faults::*;
    pub use super::guard::*;
    pub use super::policy::*;
    pub use super::wire::*;
}

mod constants {
    pub const KAMACITE_FLEET_DOMAIN_SCHEMA_BLAKE3: &str = kamacite_core::fleet_domain_types::SCHEMA_BLAKE3;
    pub const MANTLE_GC_LEASE_SCHEMA: &str = kamacite_core::fleet_domain_types::MantleGcLease::SCHEMA_VERSION;
    pub const MANTLE_GC_PLAN_SCHEMA: &str = "aspen.mantle.gc-plan.v1";
    pub const MANTLE_GC_DECISION_SCHEMA: &str = "aspen.mantle.gc-decision.v1";
    pub const FLAKE_REPLAY_V1_SCHEMA: &str = kamacite_core::fleet_domain_types::FlakeReplayRecord::SCHEMA_VERSION;
    pub const DEBUG_SNAPSHOT_V1_SCHEMA: &str = "mantle.debug-snapshot.v1";
    pub const FLAKE_REPLAY_INDEX_SCHEMA: &str = "aspen.mantle.flake-replay-index.v1";

    pub const ALLOWED_FLAKE_REPLAY_SCHEMAS: [&str; 2] = [FLAKE_REPLAY_V1_SCHEMA, DEBUG_SNAPSHOT_V1_SCHEMA];

    pub const MANTLE_GC_DECISION_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.gc-decision.v1\0";
    pub const FLAKE_REPLAY_RECORD_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.flake-replay-record.v1\0";
    pub const FLAKE_REPLAY_INDEX_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.flake-replay-index.v1\0";

    pub const DEFAULT_PROTECTED_TCB_PATHS: [&str; 2] =
        ["/etc/onixos/fleet-tcb-ca-path", "/run/current-system/onixos-rescue"];
}

pub use self::constants::*;
pub use self::exports::*;
