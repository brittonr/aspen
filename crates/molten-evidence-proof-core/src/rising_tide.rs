//! Pure Aspen-owned Rising-Tide provenance receipts, generation-fenced `fabric_time` schedules,
//! fail-closed world promotion gate, and 9-repo × 6-column fleet capability matrix projection.
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

#[path = "rising_tide/promotion.rs"]
mod advance;
#[path = "rising_tide/breakglass.rs"]
mod breakglass;
#[path = "rising_tide/schedule.rs"]
mod cadence;
#[path = "rising_tide/crypto.rs"]
mod crypto;
#[path = "rising_tide/error.rs"]
mod fault;
#[path = "rising_tide/matrix.rs"]
mod grid;
#[path = "rising_tide/policy.rs"]
mod rules;
#[path = "rising_tide/receipt.rs"]
mod stamp;
#[path = "rising_tide/envelope.rs"]
mod wire;

#[cfg(test)]
#[path = "rising_tide/tests/mod.rs"]
mod tests;

pub const RISING_TIDE_RECEIPT_SCHEMA: &str = "aspen.rising-tide.receipt.v1";
pub const RISING_TIDE_SCHEDULE_SCHEMA: &str = "aspen.rising-tide.schedule.v1";
pub const RISING_TIDE_DURABLE_SCHEDULE_SCHEMA: &str = "aspen.durable-schedule.v1";
pub const RISING_TIDE_BREAK_GLASS_SCHEMA: &str = "aspen.rising-tide.break-glass.v1";
pub const RISING_TIDE_PROMOTION_VERDICT_SCHEMA: &str = "aspen.rising-tide.promotion-verdict.v1";
pub const RISING_TIDE_MATRIX_SCHEMA: &str = "aspen.rising-tide.matrix.v1";

pub const RISING_TIDE_RECEIPT_SIGNING_DOMAIN: &[u8] = b"aspen.rising-tide.receipt.v1\0";
pub const RISING_TIDE_RECEIPT_ID_DOMAIN: &[u8] = b"aspen.rising-tide.receipt-id.v1\0";
pub const RISING_TIDE_BREAK_GLASS_SIGNING_DOMAIN: &[u8] = b"aspen.rising-tide.break-glass.v1\0";

pub const RISING_TIDE_REPOS: [&str; 9] = [
    "OnixOS",
    "Mantle",
    "Aspen",
    "Kiln",
    "Noble",
    "ChaosControl",
    "Tile",
    "Onix-Mesh",
    "Onix-Darwin",
];

pub const ALLOWED_BREAK_GLASS_APPROVER_KINDS: [&str; 3] =
    ["iphone-secure-enclave-faceid", "yubikey-piv", "hardware-security-key"];

pub use advance::PromotionDecision;
pub use advance::PromotionEvalInput;
pub use advance::RisingTidePromotionVerdict;
pub use advance::evaluate_world_promotion;
pub use advance::evaluate_world_promotion_with_trusted_keys;
pub use breakglass::HardwareBreakGlass;
pub use cadence::DurableScheduleV1;
pub use cadence::HostCapabilityProfile;
pub use cadence::RisingTideCatchUpPolicy;
pub use cadence::RisingTideSchedule;
pub use cadence::ScheduleEvaluation;
pub use cadence::ScheduleSkipReason;
pub use cadence::SkippedSchedule;
pub use cadence::claim_schedule_window;
pub use cadence::evaluate_due_schedules;
pub use crypto::ReceiptRejectionReason;
pub use crypto::RejectedReceipt;
pub use crypto::parse_verifying_key_id;
pub use crypto::validate_blake3_hex;
pub use crypto::verifying_key_id;
pub use fault::RisingTideError;
pub use grid::FleetCapabilityMatrix;
pub use grid::MatrixCell;
pub use grid::MatrixCellState;
pub use grid::MatrixColumn;
pub use grid::RepoCapabilityRow;
pub use grid::project_fleet_capability_matrix;
pub use grid::project_fleet_capability_matrix_with_trusted_keys;
pub use rules::KAMACITE_FLEET_DOMAIN_SCHEMA_BLAKE3;
pub use rules::KamaciteRisingTideProvenanceClass;
pub use rules::REQUIRED_RISING_TIDE_GUARD_BITS;
pub use rules::RisingTidePolicy;
pub use rules::evaluate_world_promotion_with_policy;
pub use rules::rising_tide_policy_enforces_fail_closed_guards;
pub use rules::rising_tide_policy_from_required_classes;
pub use rules::rising_tide_policy_required_classes;
pub use rules::rising_tide_provenance_policy_bit;
pub use stamp::RisingTideProvenanceClass;
pub use stamp::RisingTideReceipt;
pub use stamp::RisingTideStatus;
pub use wire::RISING_TIDE_ENVELOPE_DOMAIN;
pub use wire::decode_and_verify_rising_tide_receipt_envelope;
pub use wire::decode_rising_tide_receipt_envelope;
pub use wire::encode_rising_tide_receipt_envelope;
