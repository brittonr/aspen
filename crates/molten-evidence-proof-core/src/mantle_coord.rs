//! Pure Aspen-owned Mantle GC coordination (`MantleGcLease`, `MantleGcPlan`, fail-closed
//! `evaluate_gc_plan_safety`) and fleet-wide Flake-Replay / Debug-Snapshot index
//! (`FlakeReplayRecord`, `FlakeReplayIndex`).
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

mod bundle;
mod catalog;
mod checks;
mod faults;
mod guard;
mod hashing;
mod policy;
#[cfg(test)]
mod tests;

pub use self::bundle::FlakeReplayRecord;
pub use self::catalog::FlakeReplayIndex;
pub use self::checks::validate_blake3_hex;
pub use self::checks::validate_iroh_blob_ticket;
pub use self::checks::validate_safe_stem;
pub use self::checks::validate_store_path;
pub use self::faults::MantleCoordError;
pub use self::guard::evaluate_gc_plan_safety;
pub use self::policy::GcSafetyDecision;
pub use self::policy::MantleGcLease;
pub use self::policy::MantleGcPlan;

pub const MANTLE_GC_LEASE_SCHEMA: &str = "aspen.mantle.gc-lease.v1";
pub const MANTLE_GC_PLAN_SCHEMA: &str = "aspen.mantle.gc-plan.v1";
pub const MANTLE_GC_DECISION_SCHEMA: &str = "aspen.mantle.gc-decision.v1";
pub const FLAKE_REPLAY_V1_SCHEMA: &str = "aspen.mantle.flake-replay-index-entry.v1";
pub const DEBUG_SNAPSHOT_V1_SCHEMA: &str = "mantle.debug-snapshot.v1";
pub const FLAKE_REPLAY_INDEX_SCHEMA: &str = "aspen.mantle.flake-replay-index.v1";

pub const ALLOWED_FLAKE_REPLAY_SCHEMAS: [&str; 2] = [FLAKE_REPLAY_V1_SCHEMA, DEBUG_SNAPSHOT_V1_SCHEMA];

pub const MANTLE_GC_DECISION_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.gc-decision.v1\0";
pub const FLAKE_REPLAY_RECORD_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.flake-replay-record.v1\0";
pub const FLAKE_REPLAY_INDEX_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.flake-replay-index.v1\0";

pub const DEFAULT_PROTECTED_TCB_PATHS: [&str; 2] =
    ["/etc/onixos/fleet-tcb-ca-path", "/run/current-system/onixos-rescue"];
