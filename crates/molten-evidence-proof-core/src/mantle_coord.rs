//! Pure Aspen-owned Mantle GC coordination (`MantleGcLease`, `MantleGcPlan`, fail-closed
//! `evaluate_gc_plan_safety`) and fleet-wide Flake-Replay / Debug-Snapshot index
//! (`FlakeReplayRecord`, `FlakeReplayIndex`).
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

#[path = "mantle_coord/bundle.rs"]
mod bundle;
#[path = "mantle_coord/catalog.rs"]
mod catalog;
#[path = "mantle_coord/checks.rs"]
mod checks;
#[path = "mantle_coord/envelope_codec.rs"]
mod envelope_codec;
#[path = "mantle_coord/faults.rs"]
mod faults;
#[path = "mantle_coord/guard.rs"]
mod guard;
#[path = "mantle_coord/hashing.rs"]
mod hashing;
#[path = "mantle_coord/policy.rs"]
mod policy;
#[cfg(test)]
#[path = "mantle_coord/tests/mod.rs"]
mod tests;
#[path = "mantle_coord/envelope.rs"]
mod wire;

pub use self::bundle::FlakeReplayRecord;
pub use self::bundle::KamaciteFlakeReplayRecord;
pub use self::catalog::FlakeReplayIndex;
pub use self::checks::validate_blake3_hex;
pub use self::checks::validate_iroh_blob_ticket;
pub use self::checks::validate_safe_stem;
pub use self::checks::validate_store_path;
pub use self::faults::MantleCoordError;
pub use self::guard::evaluate_gc_plan_safety;
pub use self::policy::GcSafetyDecision;
pub use self::policy::MantleGcLease;
pub use self::policy::MantleGcLeaseExt;
pub use self::policy::MantleGcPlan;
pub use self::policy::gc_lease_is_active;
pub use self::policy::gc_lease_is_expired;
pub use self::policy::validate_gc_lease;
pub use self::wire::MANTLE_COORD_ENVELOPE_DOMAIN;
pub use self::wire::MantleGcEnvelopeReceipt;
pub use self::wire::MantleGcEnvelopeRequest;
pub use self::wire::decode_flake_replay_index_envelope;
pub use self::wire::decode_flake_replay_record_envelope;
pub use self::wire::decode_gc_lease_envelope;
pub use self::wire::decode_gc_plan_envelope;
pub use self::wire::decode_gc_receipt_envelope;
pub use self::wire::decode_kamacite_flake_replay_record_envelope;
pub use self::wire::encode_flake_replay_index_envelope;
pub use self::wire::encode_flake_replay_record_envelope;
pub use self::wire::encode_gc_lease_envelope;
pub use self::wire::encode_gc_plan_envelope;
pub use self::wire::encode_kamacite_flake_replay_record_envelope;
pub use self::wire::evaluate_gc_plan_envelope_safety;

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
