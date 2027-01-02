//! Evaluation engine for deterministic in-place UCAN operational grant hot rotation.

use super::*;

fn validate_rotation_preconditions(input: &HotRotationEvalInput<'_>) -> core::result::Result<(), HotRotationDenial> {
    let policy = input.policy;
    let grant = input.grant;
    if policy.grant_ttl_secs == 0 {
        return Err(HotRotationDenial::InvalidPolicy("grant_ttl_secs must be > 0"));
    }
    if policy.rotation_lead_secs == 0 || policy.rotation_lead_secs >= policy.grant_ttl_secs {
        return Err(HotRotationDenial::InvalidPolicy("rotation_lead_secs must be > 0 and < grant_ttl_secs"));
    }
    if let Err(reason) = validate_grant_state(grant) {
        return Err(HotRotationDenial::InvalidGrant(reason));
    }
    if let Some(revoked_target) = first_revoked_ref(grant, input.revoked_refs) {
        return Err(HotRotationDenial::GrantRevoked {
            target_ref: revoked_target,
        });
    }
    if grant.epoch < input.min_epoch {
        return Err(HotRotationDenial::EpochRegression {
            grant_epoch: grant.epoch,
            min_epoch: input.min_epoch,
        });
    }
    if input.now_secs >= grant.expires_at_secs {
        return Err(HotRotationDenial::GrantExpired {
            expired_at_secs: grant.expires_at_secs,
            now_secs: input.now_secs,
        });
    }
    if input.now_secs.saturating_add(policy.max_clock_skew_secs) < grant.issued_at_secs {
        return Err(HotRotationDenial::InvalidGrant(
            "grant issued_at_secs is ahead of now_secs beyond max_clock_skew_secs",
        ));
    }
    debug_assert!(grant.epoch >= input.min_epoch);
    debug_assert!(input.now_secs < grant.expires_at_secs);
    Ok(())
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
    if let Err(denial) = validate_rotation_preconditions(input) {
        return UcanHotRotationDecision::Denied(denial);
    }

    let policy = input.policy;
    let grant = input.grant;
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

    debug_assert!(next_epoch > grant.epoch);
    debug_assert!(next_expires_at_secs > input.now_secs);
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
    debug_assert!(!grant.grant_id.is_empty());
    debug_assert!(grant.expires_at_secs > grant.issued_at_secs);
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
    debug_assert!(!revoked_refs.contains(&grant.grant_ref));
    debug_assert!(!revoked_refs.contains(&grant.issuer_ref));
    None
}

fn base_grant_prefix(grant_id: &str) -> &str {
    match grant_id.rsplit_once("-e") {
        Some((prefix, suffix)) if !prefix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) => prefix,
        Some(_) | None => grant_id,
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
