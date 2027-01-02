use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_membership.fencing]
pub fn validate_fencing_profile(profile: &FencingProfile) -> Vec<AssignmentIssue> {
    let mut issues = Vec::new();
    if profile.schema != FENCING_PROFILE_SCHEMA {
        issues.push(AssignmentIssue::SchemaMismatch);
    }
    validate_assignment_token(crate::shared::FieldTag("fencing-profile-id"), &profile.profile_id, &mut issues);
    for (field, value) in [
        ("fencing-profile-ref", profile.profile_ref.as_str()),
        ("fencing-authority-ref", profile.authority_ref.as_str()),
        ("fencing-effect-port-ref", profile.effect_port_ref.as_str()),
    ] {
        validate_assignment_ref(crate::shared::FieldTag(field), value, &mut issues);
    }
    issues
}

// r[impl molten.fabric_membership.fencing]
pub fn validate_assignment_authority(
    assignment: &RoleAssignment,
    authority: &AssignmentAuthoritySnapshot,
) -> Vec<AssignmentIssue> {
    let mut issues = validate_assignment(assignment);
    issues.extend(validate_fencing_profile(&authority.fencing_profile));
    authority_fence_issues(assignment, authority, &mut issues);
    issues
}

pub(super) fn authority_fence_issues(
    assignment: &RoleAssignment,
    authority: &AssignmentAuthoritySnapshot,
    issues: &mut impl VecSink<AssignmentIssue>,
) {
    if assignment.fencing_profile_ref != authority.fencing_profile.profile_ref {
        issues.push_item(AssignmentIssue::FencingProfileMismatch);
    }
    if assignment.authority_ref != authority.fencing_profile.authority_ref {
        issues.push_item(AssignmentIssue::FencingAuthorityMismatch);
    }
    authority_fence_tokens(assignment, authority, issues);
    if authority.fencing_profile.enforcement < authority.required_enforcement {
        issues.push_item(AssignmentIssue::FencingStrengthInsufficient {
            available: authority.fencing_profile.enforcement,
            required: authority.required_enforcement,
        });
    }
}

fn authority_fence_tokens(
    assignment: &RoleAssignment,
    authority: &AssignmentAuthoritySnapshot,
    issues: &mut impl VecSink<AssignmentIssue>,
) {
    if assignment.assignment_epoch != authority.enforced_assignment_epoch {
        issues.push_item(AssignmentIssue::StaleAssignmentEpoch {
            expected: authority.enforced_assignment_epoch,
            actual: assignment.assignment_epoch,
        });
    }
    if assignment.fencing_token != authority.enforced_fencing_token {
        issues.push_item(AssignmentIssue::StaleFencingToken {
            expected: authority.enforced_fencing_token,
            actual: assignment.fencing_token,
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnforcedFence {
    pub assignment_epoch: u64,
    pub fencing_token: u64,
}

// r[impl molten.fabric_membership.fencing]
pub fn validate_fenced_operation(
    assignment: &RoleAssignment,
    profile: &FencingProfile,
    operation: &FencedOperation,
    enforced: EnforcedFence,
) -> Result<(), Vec<AssignmentIssue>> {
    let mut issues = validate_assignment(assignment);
    issues.extend(validate_fencing_profile(profile));
    if assignment.state != AssignmentState::Active {
        issues.push(AssignmentIssue::AssignmentNotActive(assignment.state));
    }
    if assignment.assignment_id != operation.assignment_id
        || assignment.service_generation != operation.service_generation
    {
        issues.push(AssignmentIssue::OperationScopeMismatch);
    }
    if assignment.fencing_profile_ref != profile.profile_ref || operation.fencing_profile_ref != profile.profile_ref {
        issues.push(AssignmentIssue::FencingProfileMismatch);
    }
    if assignment.authority_ref != profile.authority_ref || operation.authority_ref != profile.authority_ref {
        issues.push(AssignmentIssue::FencingAuthorityMismatch);
    }
    if operation.assignment_epoch != assignment.assignment_epoch
        || operation.assignment_epoch != enforced.assignment_epoch
    {
        issues.push(AssignmentIssue::StaleAssignmentEpoch {
            expected: enforced.assignment_epoch,
            actual: operation.assignment_epoch,
        });
    }
    if operation.fencing_token != assignment.fencing_token || operation.fencing_token != enforced.fencing_token {
        issues.push(AssignmentIssue::StaleFencingToken {
            expected: enforced.fencing_token,
            actual: operation.fencing_token,
        });
    }
    if profile.enforcement < operation.required_enforcement {
        issues.push(AssignmentIssue::FencingStrengthInsufficient {
            available: profile.enforcement,
            required: operation.required_enforcement,
        });
    }
    debug_assert!(!issues.is_empty() || assignment.state == AssignmentState::Active);
    debug_assert!(!issues.is_empty() || operation.fencing_token == enforced.fencing_token);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

// r[impl molten.fabric_membership.drain_replace]
pub fn release_capacity_reservation(
    reservation: &CapacityReservation,
    assignment: &RoleAssignment,
) -> Result<CapacityReservation, AssignmentIssue> {
    if assignment.state != AssignmentState::Released {
        return Err(AssignmentIssue::AssignmentNotReleased(assignment.state));
    }
    if reservation.reservation_ref != assignment.resource_reservation_ref
        || reservation.node_id != assignment.node_id
        || reservation.assignment_epoch != assignment.assignment_epoch
    {
        return Err(AssignmentIssue::ResourceReservationMismatch);
    }
    let mut released = reservation.clone();
    released.released = true;
    Ok(released)
}

// r[impl molten.fabric_membership.drain_replace]
pub fn evaluate_drain(
    assignment: &RoleAssignment,
    progress: &DrainProgress,
) -> Result<DrainDecision, Vec<AssignmentIssue>> {
    let mut issues = validate_assignment(assignment);
    if assignment.state != AssignmentState::Draining {
        issues.push(AssignmentIssue::DrainStateRequired);
    }
    if progress.assignment_id != assignment.assignment_id || progress.assignment_epoch != assignment.assignment_epoch {
        issues.push(AssignmentIssue::OperationScopeMismatch);
    }
    if progress.grace_deadline_ticks == 0 {
        issues.push(AssignmentIssue::DrainDeadlineInvalid);
    }
    if let Some(checkpoint_ref) = &progress.checkpoint_ref {
        validate_assignment_ref(crate::shared::FieldTag("drain-checkpoint-ref"), checkpoint_ref, &mut issues);
    }
    if progress.handoff_required && progress.handoff_complete && progress.checkpoint_ref.is_none() {
        issues.push(AssignmentIssue::MalformedRef("drain-checkpoint-ref"));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(assignment.state, AssignmentState::Draining);
    debug_assert!(progress.grace_deadline_ticks > 0);
    let is_handoff_satisfied = !progress.handoff_required || progress.handoff_complete;
    let is_ready_to_release =
        progress.new_work_stopped && is_handoff_satisfied && progress.role_stopped && progress.release_acknowledged;
    if is_ready_to_release {
        return Ok(DrainDecision::ReadyToRelease);
    }
    if progress.now_ticks >= progress.grace_deadline_ticks {
        return Ok(DrainDecision::ForceReleaseUncertain);
    }
    Ok(DrainDecision::Continue)
}
