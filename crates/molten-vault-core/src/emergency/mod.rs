//! Pure `#![no_std]` anti-lockout Break-Glass Local Recovery state machine.
//!
//! Guarantees that local host/vault recovery NEVER depends on network reachability
//! (`IrohPeerMesh`) or Raft consensus quorum (`molten-raft-runtime`). An operator at the physical
//! console recovers locally via EITHER:
//! 1. Offline `2-of-4` threshold KEK reconstruction using [`crate::threshold::combine_cluster_kek`]
//!    against the locally sealed root commitment, OR
//! 2. Physical hardware-key console recovery verified asymmetrically via
//!    [`HardwareAssertionVerifierPort`] against a public-key-only [`SealedLocalRecoveryAnchor`] and
//!    a machine-issued, single-use, expiring [`ConsoleRecoveryChallenge`] (zero symmetric secrets
//!    in the anchor file; zero caller-chosen challenges; capability signing key obtained via
//!    [`RecoveryCapabilityKeyPort`], never derived from anchor material).
//!
//! On success, emits a strictly local, single-node, non-delegable, `<= 15m` (`900s`) recovery
//! capability and a tamper-evident hash-chained [`BreakGlassLocalAuditReceipt`] tagged for
//! delayed reconciliation to `molten/observe/1`.

mod flow;
mod iface;
mod journal;
mod prep;
mod types;

pub use flow::BreakGlassLocalRecoveryMachine;
pub use iface::BreakGlassRecoveryPorts;
pub use iface::HardwareAssertionVerifierPort;
pub use iface::HardwareConsoleAssertionInput;
pub use iface::RecoveryCapabilityKeyPort;
pub use iface::UnwiredHardwareAssertionVerifier;
pub use iface::UnwiredRecoveryCapabilityKeyPort;
pub use journal::BreakGlassLocalAuditReceipt;
pub use journal::verify_break_glass_audit_chain;
pub use types::AdmittedHardwareRecoveryKey;
pub use types::BreakGlassRecoveryCapability;
pub use types::BreakGlassRecoveryOutcome;
pub use types::BreakGlassRecoveryPhase;
pub use types::BreakGlassRecoveryProof;
pub use types::BreakGlassRecoveryRequest;
pub use types::BreakGlassRecoveryScope;
pub use types::ConsoleRecoveryChallenge;
pub use types::IssueConsoleChallengeInput;
pub use types::SealedLocalRecoveryAnchor;

/// Canonical schema tag for [`BreakGlassRecoveryCapability`].
pub const BREAK_GLASS_LOCAL_CAPABILITY_SCHEMA: &str = "aspen.vault.break-glass-local-capability.v1";
/// Canonical schema tag for [`BreakGlassLocalAuditReceipt`].
pub const BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA: &str = "aspen.vault.break-glass-local-audit-receipt.v1";
/// Canonical schema tag for [`SealedLocalRecoveryAnchor`].
pub const SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA: &str = "aspen.vault.sealed-local-recovery-anchor.v1";
/// Hard upper bound on break-glass local recovery capability TTL in seconds (`<= 15m`).
pub const BREAK_GLASS_MAX_RECOVERY_TTL_SECS: u64 = 900;
/// Maximum lifetime of a machine-issued console recovery challenge in milliseconds (2 minutes).
pub const MAX_CONSOLE_CHALLENGE_TTL_MS: u64 = 120_000;
/// Maximum concurrent pending console recovery challenges tracked by the state machine.
pub const MAX_PENDING_CONSOLE_CHALLENGES: u64 = 64;
/// Maximum consumed single-use challenge nonces retained to block replay.
pub const MAX_USED_CONSOLE_NONCES: u64 = 1_024;
/// Maximum number of locally admitted physical hardware recovery public keys per anchor.
pub const MAX_ADMITTED_HARDWARE_RECOVERY_KEYS: u64 = 8;
/// Maximum byte length of an asymmetric hardware console assertion signature.
pub const MAX_HARDWARE_ASSERTION_SIGNATURE_BYTES: u64 = 4_096;

pub(super) const RECOVERY_CAP_KEY_CONTEXT: &str = "aspen.vault.break-glass-local-recovery-cap.v1";
pub(super) const AUDIT_RECEIPT_DIGEST_DOMAIN: &[u8] = b"aspen.vault.break-glass-local-audit-digest.v1\0";
pub(super) const CONSOLE_CHALLENGE_ID_DOMAIN: &[u8] = b"aspen.vault.break-glass-challenge-id.v1\0";
