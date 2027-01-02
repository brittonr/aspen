//! Pure currentness decisions for promotion and operator grants and intent material.
//!
//! The shell verifies signatures, reads the live branch head and grant consumption inside its
//! store write transaction, and reads stored material; these functions only compare those
//! verified facts with the immutable original plan.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One requested operator mutation and the facts it is decided against.
#[derive(Debug, Clone, Copy)]
pub struct RolloutAdminAuthorityInput<'a> {
    pub grant: &'a RolloutPermit,
    /// The exact action and object the operator is asking to change.
    pub requested: &'a RolloutPermitTarget,
    pub reservation: &'a RolloutReleaseReservation,
    pub plan: &'a RolloutBlueprint,
    pub live: &'a RolloutLiveFacts,
    pub observed_unix_seconds: u64,
}

/// Decides whether a verified grant is current for one operator mutation.
///
/// The grant must be admitted, unexpired and unconsumed, name exactly the requested action and
/// target, and be issued at the live branch head's generation under its policy. It must match the
/// immutable original plan's branch, authority and policy, and the reservation must belong to that
/// plan.
// r[impl molten.world_promotion.reconciliation]
// r[impl molten.world_commit.promotion_authority_action_and_canonical_binding]
pub fn validate_admin_authority(input: RolloutAdminAuthorityInput<'_>) -> Result<(), Vec<RolloutIssue>> {
    let mut issues = Vec::with_capacity(MAX_WORLD_PROMOTION_DIAGNOSTICS);
    push_grant_issues(input.grant, input.requested, input.live, input.observed_unix_seconds, &mut issues);
    match &input.live.head {
        Some(head) if head.branch_id == input.plan.after.branch_id => {
            if input.grant.generation != head.generation {
                issues.push(RolloutIssue::AuthorityGenerationMismatch);
            }
            if input.grant.policy_ref != head.policy_ref {
                issues.push(RolloutIssue::AuthorityPolicyMismatch);
            }
            if input.reservation.generation > head.generation {
                issues.push(RolloutIssue::AuthorityHeadStale);
            }
        }
        Some(_) | None => issues.push(RolloutIssue::AuthorityHeadStale),
    }
    let plan = input.plan;
    let reservation = input.reservation;
    let is_planned = plan.reservations.iter().any(|planned| planned.reservation_ref == reservation.reservation_ref);
    if !is_planned || reservation.promotion_ref != plan.plan_ref || reservation.operation_ref != plan.operation_ref {
        issues.push(RolloutIssue::ReservationSetMismatch);
    }
    if input.grant.branch_id != plan.after.branch_id || input.grant.authority_ref != plan.authority_ref {
        issues.push(RolloutIssue::AuthorityDenied);
    }
    if input.grant.policy_ref != plan.after.policy_ref {
        issues.push(RolloutIssue::AuthorityPolicyMismatch);
    }
    debug_assert!(is_planned || !issues.is_empty());
    debug_assert!(input.grant.admitted || !issues.is_empty());
    finish(issues)
}

/// Checks shared by every grant use: admitted, unexpired, unconsumed, and naming exactly the
/// expected action and target.
pub(super) fn push_grant_issues(
    grant: &RolloutPermit,
    expected: &RolloutPermitTarget,
    live: &RolloutLiveFacts,
    observed_unix_seconds: u64,
    issues: &mut Vec<RolloutIssue>,
) {
    if !grant.admitted {
        issues.push(RolloutIssue::AuthorityDenied);
    }
    if observed_unix_seconds >= grant.expires_at {
        issues.push(RolloutIssue::AuthorityExpired);
    }
    if live.grant_nonce_consumed {
        issues.push(RolloutIssue::AuthorityNonceConsumed);
    }
    if grant.target.action() != expected.action() {
        issues.push(RolloutIssue::AuthorityActionMismatch);
    } else if grant.target != *expected {
        issues.push(RolloutIssue::AuthorityTargetMismatch);
    }
}

fn finish(mut issues: Vec<RolloutIssue>) -> Result<(), Vec<RolloutIssue>> {
    if issues.is_empty() {
        Ok(())
    } else {
        issues.sort();
        issues.dedup();
        Err(issues)
    }
}

/// True when the material read for a plan names exactly the plan's intents:
/// one material per intent, each equal in identity, semantic, handler, adapter,
/// and release classification.
// r[impl molten.world_promotion.transaction]
pub fn intent_material_matches(plan: &RolloutBlueprint, material: &[RolloutEffectIntent]) -> bool {
    plan.intents.len() == material.len() && plan.intents.iter().all(|intent| material.contains(intent))
}
