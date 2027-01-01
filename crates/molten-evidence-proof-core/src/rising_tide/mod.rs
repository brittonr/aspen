//! Pure Aspen-owned Rising-Tide provenance receipts, generation-fenced `fabric_time` schedules,
//! fail-closed world promotion gate, and 9-repo × 6-column fleet capability matrix projection.
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

#[path = "promotion/mod.rs"]
mod advance;
mod breakglass;
#[path = "schedule/mod.rs"]
mod cadence;
mod crypto;
#[path = "error.rs"]
mod fault;
#[path = "matrix/mod.rs"]
mod grid;
#[path = "policy.rs"]
mod rules;
#[path = "receipt.rs"]
mod stamp;
#[path = "envelope.rs"]
mod wire;

#[cfg(test)]
mod tests;

mod constants {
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
}

mod exports {
    pub use super::advance::*;
    pub use super::breakglass::*;
    pub use super::cadence::*;
    pub use super::crypto::*;
    pub use super::fault::*;
    pub use super::grid::*;
    pub use super::rules::*;
    pub use super::stamp::*;
    pub use super::wire::*;
}

pub use self::constants::*;
pub use self::exports::*;
