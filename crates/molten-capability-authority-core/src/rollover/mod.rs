//! In-place UCAN operational grant hot rotation planner.
//!
//! Pure `#![no_std]` + `alloc`: evaluates operational 24-hour grants against a configurable lead
//! renewal window so nodes rotate grants smoothly in-place before expiry (eliminating external
//! 12-hour systemd renewal timers) while preserving monotonic epoch and revocation continuity.

mod engine;
#[cfg(test)]
mod tests;

pub use engine::evaluate_hot_rotation;

pub use crate::cadence::*;

/// Default operational grant lifetime: 24 hours (86,400 seconds).
pub const DEFAULT_OPERATIONAL_GRANT_TTL_SECS: u64 = 86_400;
/// Default in-place hot-rotation lead window before expiry: 2 hours (7,200 seconds).
pub const DEFAULT_ROTATION_LEAD_SECS: u64 = 7_200;
/// Domain separation context for [`UcanHotRotationPlan::plan_digest_blake3`].
pub const UCAN_HOT_ROTATION_PLAN_DOMAIN: &str = "aspen.authority.ucan-hot-rotation-plan.v1";

/// Active operational UCAN grant state tracked by a running Aspen node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UcanGrantState {
    pub grant_id: alloc::string::String,
    pub grant_ref: alloc::string::String,
    pub subject_ref: alloc::string::String,
    pub issuer_ref: alloc::string::String,
    pub scope: alloc::string::String,
    pub epoch: u64,
    pub issued_at_secs: u64,
    pub expires_at_secs: u64,
    pub revocation_epoch: u64,
    pub parent_grant_ref: Option<alloc::string::String>,
}

/// Policy governing in-place operational grant hot rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UcanHotRotationPolicy {
    pub grant_ttl_secs: u64,
    pub rotation_lead_secs: u64,
    pub max_clock_skew_secs: u64,
}

impl Default for UcanHotRotationPolicy {
    fn default() -> Self {
        Self {
            grant_ttl_secs: DEFAULT_OPERATIONAL_GRANT_TTL_SECS,
            rotation_lead_secs: DEFAULT_ROTATION_LEAD_SECS,
            max_clock_skew_secs: 30,
        }
    }
}

/// Reason why in-place UCAN hot rotation was denied fail-closed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HotRotationDenial {
    InvalidPolicy(&'static str),
    InvalidGrant(&'static str),
    GrantRevoked { target_ref: alloc::string::String },
    GrantExpired { expired_at_secs: u64, now_secs: u64 },
    EpochRegression { grant_epoch: u64, min_epoch: u64 },
}

/// Deterministic in-place hot-rotation transition plan produced when a grant enters its renewal
/// window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UcanHotRotationPlan {
    pub previous_grant_id: alloc::string::String,
    pub previous_grant_ref: alloc::string::String,
    pub next_grant_id: alloc::string::String,
    pub subject_ref: alloc::string::String,
    pub issuer_ref: alloc::string::String,
    pub scope: alloc::string::String,
    pub next_epoch: u64,
    pub next_issued_at_secs: u64,
    pub next_expires_at_secs: u64,
    pub carried_revocation_epoch: u64,
    pub plan_digest_blake3: alloc::string::String,
}

/// Result of evaluating an operational grant for in-place hot rotation at `now_secs`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum UcanHotRotationDecision {
    /// Grant is healthy and outside the renewal lead window; keep using the current grant.
    KeepCurrent {
        remaining_secs: u64,
        next_check_at_secs: u64,
    },
    /// Grant is strictly inside `[expires_at_secs - rotation_lead_secs, expires_at_secs)`; rotate
    /// in-place according to the attached plan.
    RotateInPlace(UcanHotRotationPlan),
    /// Grant cannot be rotated or trusted; fail closed.
    Denied(HotRotationDenial),
}

/// Inputs for [`evaluate_hot_rotation`].
pub struct HotRotationEvalInput<'a> {
    pub grant: &'a UcanGrantState,
    pub policy: &'a UcanHotRotationPolicy,
    pub now_secs: u64,
    pub min_epoch: u64,
    pub revoked_refs: &'a alloc::collections::BTreeSet<alloc::string::String>,
    pub cluster_revocation_epoch: u64,
}
