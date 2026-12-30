//! Pure `#![no_std]` ephemeral hardware-attested capability lease admission (`<= 15m` / `900s`
//! TTL ceiling, Zero-Trust `t3`) plus `2-of-4` threshold root quorum and offline Break-Glass Local
//! Recovery drill witnesses (`t6`).

mod grant;
mod hooks;
mod issue;
mod mint;
mod types;

pub use grant::AdmittedEphemeralCapabilityLease;
pub use grant::EphemeralCapabilityLeaseRequest;
pub use grant::EphemeralLeaseAdmissionReceipt;
pub use grant::EphemeralLeaseError;
pub use hooks::BreakGlassDrillVerifierPort;
pub use hooks::ThresholdApprovalVerifierPort;
pub use hooks::UnwiredBreakGlassDrillVerifier;
pub use hooks::UnwiredThresholdApprovalVerifier;
pub use hooks::VerifiedBreakGlassDrillWitness;
pub use hooks::VerifiedThresholdQuorumWitness;
pub use issue::admit_ephemeral_capability_lease;
pub use mint::admit_threshold_root_quorum_witness;
pub use mint::verify_break_glass_drill_receipt;
pub use types::BreakGlassDrillReceiptClaim;
pub use types::RootCustodyDomain;
pub use types::ThresholdRootAction;
pub use types::ThresholdRootApprovalClaim;
pub use types::ThresholdWitnessError;

/// Canonical schema tag for [`EphemeralLeaseAdmissionReceipt`].
pub const EPHEMERAL_LEASE_ADMISSION_RECEIPT_SCHEMA: &str = "molten.authority.ephemeral-lease-admission-receipt.v1";
/// Canonical schema tag for [`VerifiedThresholdQuorumWitness`] digest preimages.
pub const THRESHOLD_QUORUM_WITNESS_SCHEMA: &str = "molten.authority.threshold-quorum-witness.v1";
/// Canonical schema tag for [`VerifiedBreakGlassDrillWitness`] digest preimages.
pub const BREAK_GLASS_DRILL_WITNESS_SCHEMA: &str = "molten.authority.break-glass-drill-witness.v1";
/// Maximum age (seconds) for a verified Break-Glass drill receipt when evaluated for rollout.
pub const MAX_BREAK_GLASS_DRILL_AGE_SECS: u64 = 604_800;
