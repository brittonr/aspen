//! In-place UCAN operational grant hot rotation planner.
//!
//! Pure `#![no_std]` + `alloc`: evaluates operational 24-hour grants against a configurable lead
//! renewal window so nodes rotate grants smoothly in-place before expiry (eliminating external
//! 12-hour systemd renewal timers) while preserving monotonic epoch and revocation continuity.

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

/// Evaluate whether an operational UCAN grant should remain active, rotate in-place, or be denied
/// fail-closed.
///
/// Guarantees:
/// - Rejects invalid policy/grant bounds, revoked grant/subject/issuer/parent refs, epoch
///   regressions (`grant.epoch < min_epoch`), and expired grants (`now_secs >= expires_at_secs`).
/// - Triggers [`UcanHotRotationDecision::RotateInPlace`] strictly when `window_start <= now_secs <
///   expires_at_secs`, bumping `next_epoch = grant.epoch + 1` and carrying
///   `max(grant.revocation_epoch, cluster_revocation_epoch)`.
#[must_use]
pub fn evaluate_hot_rotation(input: &HotRotationEvalInput<'_>) -> UcanHotRotationDecision {
    let policy = input.policy;
    let grant = input.grant;

    if policy.grant_ttl_secs == 0 {
        return UcanHotRotationDecision::Denied(HotRotationDenial::InvalidPolicy("grant_ttl_secs must be > 0"));
    }
    if policy.rotation_lead_secs == 0 || policy.rotation_lead_secs >= policy.grant_ttl_secs {
        return UcanHotRotationDecision::Denied(HotRotationDenial::InvalidPolicy(
            "rotation_lead_secs must be > 0 and < grant_ttl_secs",
        ));
    }
    if let Err(reason) = validate_grant_state(grant) {
        return UcanHotRotationDecision::Denied(HotRotationDenial::InvalidGrant(reason));
    }

    if let Some(revoked_target) = first_revoked_ref(grant, input.revoked_refs) {
        return UcanHotRotationDecision::Denied(HotRotationDenial::GrantRevoked {
            target_ref: revoked_target,
        });
    }

    if grant.epoch < input.min_epoch {
        return UcanHotRotationDecision::Denied(HotRotationDenial::EpochRegression {
            grant_epoch: grant.epoch,
            min_epoch: input.min_epoch,
        });
    }

    if input.now_secs >= grant.expires_at_secs {
        return UcanHotRotationDecision::Denied(HotRotationDenial::GrantExpired {
            expired_at_secs: grant.expires_at_secs,
            now_secs: input.now_secs,
        });
    }

    if input.now_secs.saturating_add(policy.max_clock_skew_secs) < grant.issued_at_secs {
        return UcanHotRotationDecision::Denied(HotRotationDenial::InvalidGrant(
            "grant issued_at_secs is ahead of now_secs beyond max_clock_skew_secs",
        ));
    }

    let window_start = grant.expires_at_secs.saturating_sub(policy.rotation_lead_secs);
    if input.now_secs < window_start {
        return UcanHotRotationDecision::KeepCurrent {
            remaining_secs: grant.expires_at_secs.saturating_sub(input.now_secs),
            next_check_at_secs: window_start,
        };
    }

    let Some(next_epoch) = grant.epoch.checked_add(1) else {
        return UcanHotRotationDecision::Denied(HotRotationDenial::InvalidGrant("grant epoch overflow"));
    };
    let Some(next_expires_at_secs) = input.now_secs.checked_add(policy.grant_ttl_secs) else {
        return UcanHotRotationDecision::Denied(HotRotationDenial::InvalidGrant("grant expiry overflow"));
    };
    let carried_revocation_epoch = grant.revocation_epoch.max(input.cluster_revocation_epoch);
    let next_grant_id = alloc::format!("{}-e{next_epoch}", base_grant_prefix(&grant.grant_id));
    let plan_digest_blake3 = compute_rotation_plan_digest(&PlanDigestInput {
        grant,
        next_grant_id: &next_grant_id,
        next_epoch,
        next_issued_at_secs: input.now_secs,
        next_expires_at_secs,
        carried_revocation_epoch,
    });

    UcanHotRotationDecision::RotateInPlace(UcanHotRotationPlan {
        previous_grant_id: grant.grant_id.clone(),
        previous_grant_ref: grant.grant_ref.clone(),
        next_grant_id,
        subject_ref: grant.subject_ref.clone(),
        issuer_ref: grant.issuer_ref.clone(),
        scope: grant.scope.clone(),
        next_epoch,
        next_issued_at_secs: input.now_secs,
        next_expires_at_secs,
        carried_revocation_epoch,
        plan_digest_blake3,
    })
}

fn validate_grant_state(grant: &UcanGrantState) -> core::result::Result<(), &'static str> {
    if grant.grant_id.is_empty() || grant.scope.is_empty() {
        return Err("grant_id and scope must not be empty");
    }
    if molten_preserves_core::identity::validate_ref(&grant.grant_ref).is_err()
        || molten_preserves_core::identity::validate_ref(&grant.subject_ref).is_err()
        || molten_preserves_core::identity::validate_ref(&grant.issuer_ref).is_err()
    {
        return Err("grant_ref, subject_ref, and issuer_ref must be canonical blake3 refs");
    }
    if let Some(parent) = &grant.parent_grant_ref
        && molten_preserves_core::identity::validate_ref(parent).is_err()
    {
        return Err("parent_grant_ref must be a canonical blake3 ref");
    }
    if grant.expires_at_secs <= grant.issued_at_secs {
        return Err("grant expires_at_secs must be strictly greater than issued_at_secs");
    }
    Ok(())
}

fn first_revoked_ref(
    grant: &UcanGrantState,
    revoked_refs: &alloc::collections::BTreeSet<alloc::string::String>,
) -> Option<alloc::string::String> {
    if revoked_refs.contains(&grant.grant_id) {
        return Some(grant.grant_id.clone());
    }
    if revoked_refs.contains(&grant.grant_ref) {
        return Some(grant.grant_ref.clone());
    }
    if revoked_refs.contains(&grant.subject_ref) {
        return Some(grant.subject_ref.clone());
    }
    if revoked_refs.contains(&grant.issuer_ref) {
        return Some(grant.issuer_ref.clone());
    }
    if let Some(parent) = &grant.parent_grant_ref
        && revoked_refs.contains(parent)
    {
        return Some(parent.clone());
    }
    None
}

fn base_grant_prefix(grant_id: &str) -> &str {
    match grant_id.rsplit_once("-e") {
        Some((prefix, suffix)) if !prefix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) => prefix,
        _ => grant_id,
    }
}

struct PlanDigestInput<'a> {
    grant: &'a UcanGrantState,
    next_grant_id: &'a str,
    next_epoch: u64,
    next_issued_at_secs: u64,
    next_expires_at_secs: u64,
    carried_revocation_epoch: u64,
}

fn compute_rotation_plan_digest(input: &PlanDigestInput<'_>) -> alloc::string::String {
    let mut bytes = alloc::vec::Vec::new();
    for field in [
        input.grant.grant_id.as_str(),
        input.grant.grant_ref.as_str(),
        input.next_grant_id,
        input.grant.subject_ref.as_str(),
        input.grant.issuer_ref.as_str(),
        input.grant.scope.as_str(),
    ] {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field.as_bytes());
    }
    bytes.extend_from_slice(&input.next_epoch.to_le_bytes());
    bytes.extend_from_slice(&input.next_issued_at_secs.to_le_bytes());
    bytes.extend_from_slice(&input.next_expires_at_secs.to_le_bytes());
    bytes.extend_from_slice(&input.carried_revocation_epoch.to_le_bytes());
    molten_preserves_core::identity::domain_ref(UCAN_HOT_ROTATION_PLAN_DOMAIN, &bytes).into_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRANT_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const SUBJECT_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
    const ISSUER_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";

    fn sample_grant() -> UcanGrantState {
        UcanGrantState {
            grant_id: alloc::string::String::from("node-aspen1-op-e3"),
            grant_ref: alloc::string::String::from(GRANT_REF),
            subject_ref: alloc::string::String::from(SUBJECT_REF),
            issuer_ref: alloc::string::String::from(ISSUER_REF),
            scope: alloc::string::String::from("cluster:aspen/node:aspen1"),
            epoch: 3,
            issued_at_secs: 1_000,
            expires_at_secs: 1_000 + DEFAULT_OPERATIONAL_GRANT_TTL_SECS,
            revocation_epoch: 7,
            parent_grant_ref: None,
        }
    }

    #[test]
    fn hot_rotation_triggers_strictly_inside_renewal_window_and_refuses_revoked_or_expired() {
        let grant = sample_grant();
        let policy = UcanHotRotationPolicy::default();
        let empty_revocations = alloc::collections::BTreeSet::new();
        let window_start = grant.expires_at_secs - policy.rotation_lead_secs;

        // Before renewal window -> KeepCurrent.
        assert_eq!(
            evaluate_hot_rotation(&HotRotationEvalInput {
                grant: &grant,
                policy: &policy,
                now_secs: window_start - 1,
                min_epoch: 3,
                revoked_refs: &empty_revocations,
                cluster_revocation_epoch: 9,
            }),
            UcanHotRotationDecision::KeepCurrent {
                remaining_secs: policy.rotation_lead_secs + 1,
                next_check_at_secs: window_start,
            }
        );

        // Strictly inside renewal window -> RotateInPlace with monotonic epoch & revocation continuity.
        let decision = evaluate_hot_rotation(&HotRotationEvalInput {
            grant: &grant,
            policy: &policy,
            now_secs: window_start,
            min_epoch: 3,
            revoked_refs: &empty_revocations,
            cluster_revocation_epoch: 9,
        });
        match decision {
            UcanHotRotationDecision::RotateInPlace(plan) => {
                assert_eq!(plan.previous_grant_id, "node-aspen1-op-e3");
                assert_eq!(plan.next_grant_id, "node-aspen1-op-e4");
                assert_eq!(plan.next_epoch, 4);
                assert_eq!(plan.next_issued_at_secs, window_start);
                assert_eq!(plan.next_expires_at_secs, window_start + DEFAULT_OPERATIONAL_GRANT_TTL_SECS);
                assert_eq!(plan.carried_revocation_epoch, 9);
                assert!(plan.plan_digest_blake3.starts_with("blake3:"));
            }
            other => panic!("expected RotateInPlace, got {other:?}"),
        }

        // At or after expiry -> Denied(GrantExpired).
        assert_eq!(
            evaluate_hot_rotation(&HotRotationEvalInput {
                grant: &grant,
                policy: &policy,
                now_secs: grant.expires_at_secs,
                min_epoch: 3,
                revoked_refs: &empty_revocations,
                cluster_revocation_epoch: 9,
            }),
            UcanHotRotationDecision::Denied(HotRotationDenial::GrantExpired {
                expired_at_secs: grant.expires_at_secs,
                now_secs: grant.expires_at_secs,
            })
        );

        // Revoked grant ref -> Denied(GrantRevoked) even inside renewal window.
        let mut revoked = alloc::collections::BTreeSet::new();
        revoked.insert(alloc::string::String::from(GRANT_REF));
        assert_eq!(
            evaluate_hot_rotation(&HotRotationEvalInput {
                grant: &grant,
                policy: &policy,
                now_secs: window_start,
                min_epoch: 3,
                revoked_refs: &revoked,
                cluster_revocation_epoch: 9,
            }),
            UcanHotRotationDecision::Denied(HotRotationDenial::GrantRevoked {
                target_ref: alloc::string::String::from(GRANT_REF),
            })
        );

        // Epoch regression -> Denied(EpochRegression).
        assert_eq!(
            evaluate_hot_rotation(&HotRotationEvalInput {
                grant: &grant,
                policy: &policy,
                now_secs: window_start,
                min_epoch: 4,
                revoked_refs: &empty_revocations,
                cluster_revocation_epoch: 9,
            }),
            UcanHotRotationDecision::Denied(HotRotationDenial::EpochRegression {
                grant_epoch: 3,
                min_epoch: 4,
            })
        );
    }
}
