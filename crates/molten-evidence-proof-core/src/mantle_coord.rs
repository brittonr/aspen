//! Pure Aspen-owned Mantle GC coordination (`MantleGcLease`, `MantleGcPlan`, fail-closed
//! `evaluate_gc_plan_safety`) and fleet-wide Flake-Replay / Debug-Snapshot index
//! (`FlakeReplayRecord`, `FlakeReplayIndex`).
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

mod bundle;
mod catalog;
mod checks;
mod envelope;
mod envelope_codec;
mod faults;
mod guard;
mod hashing;
mod policy;
#[cfg(test)]
mod tests;

pub use self::bundle::FlakeReplayRecord;
pub use self::bundle::KamaciteFlakeReplayRecord;
pub use self::catalog::FlakeReplayIndex;
pub use self::checks::validate_blake3_hex;
pub use self::checks::validate_iroh_blob_ticket;
pub use self::checks::validate_safe_stem;
pub use self::checks::validate_store_path;
pub use self::envelope::MANTLE_COORD_ENVELOPE_DOMAIN;
pub use self::envelope::MantleGcEnvelopeReceipt;
pub use self::envelope::MantleGcEnvelopeRequest;
pub use self::envelope::decode_flake_replay_index_envelope;
pub use self::envelope::decode_flake_replay_record_envelope;
pub use self::envelope::decode_gc_lease_envelope;
pub use self::envelope::decode_gc_plan_envelope;
pub use self::envelope::decode_gc_receipt_envelope;
pub use self::envelope::decode_kamacite_flake_replay_record_envelope;
pub use self::envelope::encode_flake_replay_index_envelope;
pub use self::envelope::encode_flake_replay_record_envelope;
pub use self::envelope::encode_gc_lease_envelope;
pub use self::envelope::encode_gc_plan_envelope;
pub use self::envelope::encode_kamacite_flake_replay_record_envelope;
pub use self::envelope::evaluate_gc_plan_envelope_safety;
pub use self::faults::MantleCoordError;
pub use self::guard::evaluate_gc_plan_safety;
pub use self::policy::GcSafetyDecision;
pub use self::policy::MantleGcLease;
pub use self::policy::MantleGcLeaseExt;
pub use self::policy::MantleGcPlan;
pub use self::policy::gc_lease_is_active;
pub use self::policy::gc_lease_is_expired;
pub use self::policy::validate_gc_lease;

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
