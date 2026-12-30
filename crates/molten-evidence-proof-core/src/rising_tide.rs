//! Pure Aspen-owned Rising-Tide provenance receipts, generation-fenced `fabric_time` schedules,
//! fail-closed world promotion gate, and 9-repo × 6-column fleet capability matrix projection.
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

mod breakglass;
mod crypto;
mod envelope;
mod error;
mod matrix;
mod policy;
mod promotion;
mod receipt;
mod schedule;

#[cfg(test)]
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

pub use breakglass::HardwareBreakGlass;
pub use crypto::ReceiptRejectionReason;
pub use crypto::RejectedReceipt;
pub use crypto::parse_verifying_key_id;
pub use crypto::validate_blake3_hex;
pub use crypto::verifying_key_id;
pub use envelope::RISING_TIDE_ENVELOPE_DOMAIN;
pub use envelope::decode_and_verify_rising_tide_receipt_envelope;
pub use envelope::decode_rising_tide_receipt_envelope;
pub use envelope::encode_rising_tide_receipt_envelope;
pub use error::RisingTideError;
pub use matrix::FleetCapabilityMatrix;
pub use matrix::MatrixCell;
pub use matrix::MatrixCellState;
pub use matrix::MatrixColumn;
pub use matrix::RepoCapabilityRow;
pub use matrix::project_fleet_capability_matrix;
pub use matrix::project_fleet_capability_matrix_with_trusted_keys;
pub use policy::KAMACITE_FLEET_DOMAIN_SCHEMA_BLAKE3;
pub use policy::KamaciteRisingTideProvenanceClass;
pub use policy::REQUIRED_RISING_TIDE_GUARD_BITS;
pub use policy::RisingTidePolicy;
pub use policy::evaluate_world_promotion_with_policy;
pub use policy::rising_tide_policy_enforces_fail_closed_guards;
pub use policy::rising_tide_policy_from_required_classes;
pub use policy::rising_tide_policy_required_classes;
pub use policy::rising_tide_provenance_policy_bit;
pub use promotion::PromotionDecision;
pub use promotion::PromotionEvalInput;
pub use promotion::RisingTidePromotionVerdict;
pub use promotion::evaluate_world_promotion;
pub use promotion::evaluate_world_promotion_with_trusted_keys;
pub use receipt::RisingTideProvenanceClass;
pub use receipt::RisingTideReceipt;
pub use receipt::RisingTideStatus;
pub use schedule::DurableScheduleV1;
pub use schedule::HostCapabilityProfile;
pub use schedule::RisingTideCatchUpPolicy;
pub use schedule::RisingTideSchedule;
pub use schedule::ScheduleEvaluation;
pub use schedule::ScheduleSkipReason;
pub use schedule::SkippedSchedule;
pub use schedule::claim_schedule_window;
pub use schedule::evaluate_due_schedules;
