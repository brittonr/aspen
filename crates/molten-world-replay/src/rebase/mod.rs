//! Per-vat capability-surface digests and BLAKE3 early-cutoff planning for
//! policy-rebaseable distributed Molten world histories.
//!
//! When a global policy update swaps `policy_v1 -> policy_v2`, each vat's
//! policy-relevant capability slice is canonically hashed into a
//! [`VatCapabilityFootprintDigest`]. Vats whose capability surface digest is
//! unchanged across the policy update hit [`VatRecutDecision::SkipEarlyCutoff`]
//! and reuse their verified prior `final_state_hash` without replaying their
//! effect log; vats whose capability surface changed (or that lack a verified
//! baseline) are scheduled for [`VatRecutDecision::ReplayRequired`].

mod digest;
mod error;
mod plan;
mod surface;
#[cfg(test)]
mod tests;

pub use self::digest::is_canonical_blake3_hex;
pub use self::error::RuleRecutFailure;
pub use self::plan::RuleRecutSchedule;
pub use self::surface::VatBaselineState;
pub use self::surface::VatCapabilityFootprintDigest;
pub use self::surface::VatCapabilitySliceEntry;
pub use self::surface::VatPlaybackReason;
pub use self::surface::VatRecutDecision;

/// Domain-separation tag for per-vat capability-surface digests.
pub const VAT_CAPABILITY_SURFACE_DOMAIN_V1: &str = "aspen.vat-capability-surface.v1";

/// Domain-separation tag for deterministic policy-rebase plans.
pub const POLICY_REBASE_PLAN_DOMAIN_V1: &str = "aspen.policy-rebase-plan.v1";

/// Expected lowercase hex length of a BLAKE3-256 digest.
pub const BLAKE3_HEX_LEN: usize = 64;

/// Maximum number of vats admitted in a single policy-rebase plan.
pub const MAX_REBASE_VATS: usize = 4096;

/// Maximum number of capability slice entries admitted for a single vat.
pub const MAX_VAT_CAPABILITIES: usize = 1024;

/// Maximum byte length of a vat identifier or capability string field.
pub const MAX_POLICY_REBASE_TEXT_BYTES: usize = 512;
