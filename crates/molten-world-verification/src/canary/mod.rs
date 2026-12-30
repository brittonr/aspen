//! End-to-end shadow live-upgrade verification, atomic promotion, and reliability auto-rollback
//! coordinator (`r[aspen.w9.shadow_live_upgrade]`).
//!
//! Coordinates explicit typed ports across:
//! 1. `molten-executable-extent` (`ExtentAdmissionPort`)
//! 2. `molten-wasm-policy-core` (`WasmPolicyPort`)
//! 3. `molten-spacewasm` (`SpaceWasmShadowPort`)
//! 4. `molten-world-verification` (`WorldParityVerificationPort`)
//! 5. `molten-reliability-model-core` (`ReliabilitySloPort`)
//!
//! **Fail-closed no-mutation law**: Any denial from ANY port aborts promotion with the exact typed
//! [`ShadowUpgradeGateError`] and ZERO mutation to [`ActiveWorldSnapshot`]. Post-promotion SLO
//! regression triggers deterministic atomic rollback to the retained pre-upgrade snapshot.

mod ports;
mod runner;
mod sealing;
#[cfg(test)]
mod tests;
mod types;

pub use ports::ExtentAdmissionPort;
pub use ports::ReliabilitySloPort;
pub use ports::SpaceWasmShadowPort;
pub use ports::WasmPolicyPort;
pub use ports::WorldParityVerificationPort;
pub use runner::ShadowUpgradeCoordinator;
pub use runner::ShadowUpgradePorts;
pub use sealing::verify_shadow_upgrade_gate_receipt;
pub use types::ActiveWorldSnapshot;
pub use types::ShadowRebaseOutcome;
pub use types::ShadowUpgradeCandidate;
pub use types::ShadowUpgradeGateError;
pub use types::ShadowUpgradeGateReceipt;

/// Canonical schema identifier for Wave 9 shadow live-upgrade verification receipts.
pub const SHADOW_UPGRADE_GATE_SCHEMA_V1: &str = "aspen.shadow-live-upgrade-gate.v1";

/// Canonical Preserves record label for shadow live-upgrade gate receipts.
pub const SHADOW_UPGRADE_GATE_RECORD: &str = "aspen-shadow-live-upgrade-receipt-v1";

/// Domain-separation context for canonical shadow live-upgrade receipt digests.
pub const SHADOW_UPGRADE_GATE_DOMAIN_V1: &str = "aspen.shadow-live-upgrade-gate.v1";

/// Maximum receipts retained inside one [`ShadowUpgradeCoordinator`].
pub const MAX_SHADOW_UPGRADE_RECEIPTS: usize = 256;
