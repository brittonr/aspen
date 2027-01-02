//! Fleet GC pin lease, eviction plan, and fail-closed safety decision types.
// r[impl molten.kamacite.vein_generated_nostd_domain_types]

pub use kamacite_core::fleet_domain_types::MantleGcLease;

use super::checks::*;
use super::*;

/// Behavioral validation and expiry extension methods for the canonical Kamacite
/// [`MantleGcLease`] domain type (`aspen.mantle.gc-lease.v1`).
pub trait MantleGcLeaseExt {
    /// Validates all structural invariants of a fleet GC pin lease.
    fn validate(&self) -> Result<(), MantleCoordError>;

    /// Returns `true` once `now_ms >= expires_at_ms`.
    ///
    /// Note: when `now_ms < created_at_ms` (e.g. under cross-host clock skew), this returns
    /// `false` so the lease stays fail-closed active until `expires_at_ms` is reached.
    fn is_expired(&self, now_ms: u64) -> bool;

    /// Returns `true` when the lease is still active at `now_ms` (including fail-closed active
    /// when `now_ms < created_at_ms` under cross-host clock skew).
    fn is_active(&self, now_ms: u64) -> bool;
}

/// Validates all structural invariants of a canonical Kamacite [`MantleGcLease`].
pub fn validate_gc_lease(lease: &MantleGcLease) -> Result<(), MantleCoordError> {
    if lease.schema != MANTLE_GC_LEASE_SCHEMA {
        return Err(MantleCoordError::InvalidSchema {
            expected: MANTLE_GC_LEASE_SCHEMA,
            actual: lease.schema.clone(),
        });
    }
    validate_safe_stem(&lease.lease_id, molten_preserves_core::view::FieldLabel("lease_id"))?;
    validate_safe_stem(&lease.host, molten_preserves_core::view::FieldLabel("host"))?;
    if lease.pinned_store_paths.is_empty() {
        return Err(MantleCoordError::InvalidLease(alloc::string::String::from(
            "pinned_store_paths must not be empty",
        )));
    }
    for path in &lease.pinned_store_paths {
        validate_store_path(path, molten_preserves_core::view::FieldLabel("pinned_store_paths"))?;
    }
    if lease.expires_at_ms <= lease.created_at_ms {
        return Err(MantleCoordError::InvalidLease(alloc::format!(
            "expires_at_ms ({}) must be > created_at_ms ({})",
            lease.expires_at_ms,
            lease.created_at_ms
        )));
    }
    debug_assert!(!lease.pinned_store_paths.is_empty());
    debug_assert!(lease.expires_at_ms > lease.created_at_ms);
    Ok(())
}

/// Returns `true` once `now_ms >= lease.expires_at_ms`.
#[must_use]
pub const fn gc_lease_is_expired(lease: &MantleGcLease, now_ms: u64) -> bool {
    now_ms >= lease.expires_at_ms
}

/// Returns `true` while `lease` remains active at `now_ms` (fail-closed under clock skew).
#[must_use]
pub const fn gc_lease_is_active(lease: &MantleGcLease, now_ms: u64) -> bool {
    !gc_lease_is_expired(lease, now_ms)
}

impl MantleGcLeaseExt for MantleGcLease {
    fn validate(&self) -> Result<(), MantleCoordError> {
        validate_gc_lease(self)
    }

    fn is_expired(&self, now_ms: u64) -> bool {
        gc_lease_is_expired(self, now_ms)
    }

    fn is_active(&self, now_ms: u64) -> bool {
        gc_lease_is_active(self, now_ms)
    }
}

/// Candidate `mantle store gc` eviction plan submitted by a host for Aspen coordination.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MantleGcPlan {
    pub host: alloc::string::String,
    pub store_dir: alloc::string::String,
    pub plan_digest_blake3: alloc::string::String,
    pub evict_paths: alloc::vec::Vec<alloc::string::String>,
    pub generation_fence: u64,
    pub fabric_time_ms: u64,
    pub override_reason: Option<alloc::string::String>,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}

/// Fail-closed decision returned by [`super::evaluate_gc_plan_safety`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum GcSafetyDecision {
    Allow {
        schema: alloc::string::String,
        host: alloc::string::String,
        store_dir: alloc::string::String,
        plan_digest_blake3: alloc::string::String,
        generation_fence: u64,
        fabric_time_ms: u64,
        evict_paths: alloc::vec::Vec<alloc::string::String>,
        decision_digest_blake3: alloc::string::String,
        active_lease_ids: alloc::vec::Vec<alloc::string::String>,
        non_claims: alloc::vec::Vec<alloc::string::String>,
    },
    Deny {
        schema: alloc::string::String,
        host: alloc::string::String,
        plan_digest_blake3: alloc::string::String,
        fabric_time_ms: u64,
        conflicting_paths: alloc::vec::Vec<alloc::string::String>,
        blocking_lease_ids: alloc::vec::Vec<alloc::string::String>,
        reason: alloc::string::String,
    },
}

impl GcSafetyDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow { .. })
    }

    pub fn decision_digest_blake3(&self) -> Option<&str> {
        match self {
            Self::Allow {
                decision_digest_blake3, ..
            } => Some(decision_digest_blake3.as_str()),
            Self::Deny { .. } => None,
        }
    }

    pub fn conflicting_paths(&self) -> &[alloc::string::String] {
        match self {
            Self::Allow { .. } => &[],
            Self::Deny { conflicting_paths, .. } => conflicting_paths.as_slice(),
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Allow { .. } => None,
            Self::Deny { reason, .. } => Some(reason.as_str()),
        }
    }
}
