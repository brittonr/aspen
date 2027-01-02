use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_membership.recruitment]
// r[impl molten.fabric_membership.fencing]
pub fn propose_assignment(proposal: &AssignmentProposal) -> Result<RoleAssignment, Vec<AssignmentIssue>> {
    let issues = validate_proposal(proposal);
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(proposal.service_generation > 0 && proposal.assignment_epoch > 0);
    debug_assert!(proposal.fencing_token > 0);
    Ok(RoleAssignment {
        schema: ROLE_ASSIGNMENT_SCHEMA.to_string(),
        assignment_id: proposal.assignment_id.clone(),
        extension_id: proposal.extension_id.clone(),
        service_id: proposal.service_id.clone(),
        role_id: proposal.role_id.clone(),
        role_kind: proposal.role_kind.clone(),
        node_id: proposal.node_id.clone(),
        service_generation: proposal.service_generation,
        assignment_epoch: proposal.assignment_epoch,
        fencing_token: proposal.fencing_token,
        fencing_profile_ref: proposal.fencing_profile_ref.clone(),
        resource_reservation_ref: proposal.resource_reservation_ref.clone(),
        placement_plan_ref: proposal.placement_plan_ref.clone(),
        authority_ref: proposal.authority_ref.clone(),
        durable_state_ref: proposal.durable_state_ref.clone(),
        predecessor_assignment_ref: proposal.predecessor_assignment_ref.clone(),
        predecessor_epoch: proposal.predecessor_epoch,
        state: AssignmentState::Proposed,
        uncertain_old_owner: false,
        transition_refs: Vec::new(),
    })
}

fn validate_proposal(proposal: &AssignmentProposal) -> Vec<AssignmentIssue> {
    let mut issues = Vec::new();
    for (field, value) in [
        ("assignment-id", proposal.assignment_id.as_str()),
        ("extension-id", proposal.extension_id.as_str()),
        ("service-id", proposal.service_id.as_str()),
        ("role-id", proposal.role_id.as_str()),
        ("role-kind", proposal.role_kind.as_str()),
        ("node-id", proposal.node_id.as_str()),
    ] {
        validate_assignment_token(crate::shared::FieldTag(field), value, &mut issues);
    }
    for (field, value) in [
        ("fencing-profile-ref", proposal.fencing_profile_ref.as_str()),
        ("resource-reservation-ref", proposal.resource_reservation_ref.as_str()),
        ("placement-plan-ref", proposal.placement_plan_ref.as_str()),
        ("authority-ref", proposal.authority_ref.as_str()),
    ] {
        validate_assignment_ref(crate::shared::FieldTag(field), value, &mut issues);
    }
    for (field, value) in [
        ("durable-state-ref", proposal.durable_state_ref.as_deref()),
        ("predecessor-assignment-ref", proposal.predecessor_assignment_ref.as_deref()),
    ] {
        if let Some(value) = value {
            validate_assignment_ref(crate::shared::FieldTag(field), value, &mut issues);
        }
    }
    if proposal.service_generation == 0 {
        issues.push(AssignmentIssue::ZeroServiceGeneration);
    }
    if proposal.assignment_epoch == 0 {
        issues.push(AssignmentIssue::ZeroAssignmentEpoch);
    }
    if proposal.fencing_token == 0 {
        issues.push(AssignmentIssue::ZeroFencingToken);
    }
    if proposal.predecessor_assignment_ref.is_some() != proposal.predecessor_epoch.is_some() {
        issues.push(AssignmentIssue::PredecessorFieldsIncomplete);
    }
    if proposal.predecessor_epoch.is_some_and(|epoch| proposal.assignment_epoch <= epoch) {
        issues.push(AssignmentIssue::SuccessorEpochNotAdvanced);
    }
    debug_assert!(!issues.is_empty() || proposal.service_generation > 0);
    debug_assert!(!issues.is_empty() || proposal.fencing_token > 0);
    issues
}

// r[impl molten.modularity.fabric_boundary.core]
// r[impl molten.modularity.fabric_boundary.core.plan]
// r[impl molten.fabric_membership.recruitment]
pub fn apply_assignment_command(
    assignment: &RoleAssignment,
    command: &AssignmentCommand,
) -> Result<AssignmentTransition, Vec<AssignmentIssue>> {
    let mut issues = validate_assignment(assignment);
    validate_assignment_token(crate::shared::FieldTag("command-assignment-id"), &command.assignment_id, &mut issues);
    validate_assignment_ref(crate::shared::FieldTag("command-transition-ref"), &command.transition_ref, &mut issues);
    if command.assignment_id != assignment.assignment_id {
        issues.push(AssignmentIssue::AssignmentIdentityMismatch);
    }
    if command.service_generation != assignment.service_generation {
        issues.push(AssignmentIssue::StaleServiceGeneration {
            expected: assignment.service_generation,
            actual: command.service_generation,
        });
    }
    if command.assignment_epoch != assignment.assignment_epoch {
        issues.push(AssignmentIssue::StaleAssignmentEpoch {
            expected: assignment.assignment_epoch,
            actual: command.assignment_epoch,
        });
    }
    if command.fencing_token != assignment.fencing_token {
        issues.push(AssignmentIssue::StaleFencingToken {
            expected: assignment.fencing_token,
            actual: command.fencing_token,
        });
    }
    if assignment.transition_refs.contains(&command.transition_ref) {
        issues.push(AssignmentIssue::DuplicateTransitionRef);
    }
    if assignment.transition_refs.len() >= MAX_MEMBERSHIP_ITEMS {
        issues.push(AssignmentIssue::TransitionLimitExceeded);
    }
    let next_state = transition_state(assignment.state, command.kind).unwrap_or_else(|| {
        issues.push(AssignmentIssue::InvalidTransition {
            state: assignment.state,
            command: command.kind,
        });
        assignment.state
    });
    if command.uncertain_old_owner
        && !matches!(
            command.kind,
            AssignmentCommandKind::BeginReplacement | AssignmentCommandKind::Fail | AssignmentCommandKind::Quarantine
        )
    {
        issues.push(AssignmentIssue::InvalidTransition {
            state: assignment.state,
            command: command.kind,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = assignment.clone();
    next.state = next_state;
    next.uncertain_old_owner |= command.uncertain_old_owner;
    next.transition_refs.push(command.transition_ref.clone());
    debug_assert_eq!(next.transition_refs.len(), assignment.transition_refs.len().saturating_add(1));
    debug_assert_ne!(next.state, assignment.state);
    Ok(AssignmentTransition {
        previous_state: assignment.state,
        next,
        kind: command.kind,
    })
}

fn transition_state(state: AssignmentState, command: AssignmentCommandKind) -> Option<AssignmentState> {
    match (state, command) {
        (AssignmentState::Proposed, AssignmentCommandKind::Reserve) => Some(AssignmentState::Reserved),
        (AssignmentState::Reserved, AssignmentCommandKind::Assign) => Some(AssignmentState::Assigned),
        (AssignmentState::Assigned, AssignmentCommandKind::Acknowledge) => Some(AssignmentState::Acknowledged),
        (AssignmentState::Acknowledged, AssignmentCommandKind::Activate) => Some(AssignmentState::Active),
        (AssignmentState::Active, AssignmentCommandKind::BeginDrain) => Some(AssignmentState::Draining),
        (
            AssignmentState::Active | AssignmentState::Draining | AssignmentState::Failed,
            AssignmentCommandKind::BeginReplacement,
        ) => Some(AssignmentState::Replacing),
        (
            AssignmentState::Reserved
            | AssignmentState::Assigned
            | AssignmentState::Acknowledged
            | AssignmentState::Draining
            | AssignmentState::Replacing
            | AssignmentState::Failed,
            AssignmentCommandKind::Release,
        ) => Some(AssignmentState::Released),
        (
            AssignmentState::Proposed
            | AssignmentState::Reserved
            | AssignmentState::Assigned
            | AssignmentState::Acknowledged
            | AssignmentState::Active
            | AssignmentState::Draining
            | AssignmentState::Replacing,
            AssignmentCommandKind::Fail,
        ) => Some(AssignmentState::Failed),
        (state, AssignmentCommandKind::Quarantine) if !state.is_terminal() => Some(AssignmentState::Quarantined),
        _ => None,
    }
}

pub fn validate_assignment(assignment: &RoleAssignment) -> Vec<AssignmentIssue> {
    let mut issues = Vec::new();
    if assignment.schema != ROLE_ASSIGNMENT_SCHEMA {
        issues.push(AssignmentIssue::SchemaMismatch);
    }
    for (field, value) in [
        ("assignment-id", assignment.assignment_id.as_str()),
        ("extension-id", assignment.extension_id.as_str()),
        ("service-id", assignment.service_id.as_str()),
        ("role-id", assignment.role_id.as_str()),
        ("role-kind", assignment.role_kind.as_str()),
        ("node-id", assignment.node_id.as_str()),
    ] {
        validate_assignment_token(crate::shared::FieldTag(field), value, &mut issues);
    }
    for (field, value) in [
        ("fencing-profile-ref", assignment.fencing_profile_ref.as_str()),
        ("resource-reservation-ref", assignment.resource_reservation_ref.as_str()),
        ("placement-plan-ref", assignment.placement_plan_ref.as_str()),
        ("authority-ref", assignment.authority_ref.as_str()),
    ] {
        validate_assignment_ref(crate::shared::FieldTag(field), value, &mut issues);
    }
    for (field, value) in [
        ("durable-state-ref", assignment.durable_state_ref.as_deref()),
        ("predecessor-assignment-ref", assignment.predecessor_assignment_ref.as_deref()),
    ] {
        if let Some(value) = value {
            validate_assignment_ref(crate::shared::FieldTag(field), value, &mut issues);
        }
    }
    if assignment.service_generation == 0 {
        issues.push(AssignmentIssue::ZeroServiceGeneration);
    }
    if assignment.assignment_epoch == 0 {
        issues.push(AssignmentIssue::ZeroAssignmentEpoch);
    }
    if assignment.fencing_token == 0 {
        issues.push(AssignmentIssue::ZeroFencingToken);
    }
    if assignment.predecessor_assignment_ref.is_some() != assignment.predecessor_epoch.is_some() {
        issues.push(AssignmentIssue::PredecessorFieldsIncomplete);
    }
    if assignment.predecessor_epoch.is_some_and(|epoch| assignment.assignment_epoch <= epoch) {
        issues.push(AssignmentIssue::SuccessorEpochNotAdvanced);
    }
    if assignment.transition_refs.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push(AssignmentIssue::TransitionLimitExceeded);
    }
    let unique_transition_refs = assignment.transition_refs.iter().collect::<alloc::collections::BTreeSet<_>>();
    if unique_transition_refs.len() != assignment.transition_refs.len() {
        issues.push(AssignmentIssue::DuplicateTransitionRef);
    }
    for transition_ref in &assignment.transition_refs {
        validate_assignment_ref(crate::shared::FieldTag("assignment-transition-ref"), transition_ref, &mut issues);
    }
    debug_assert!(!issues.is_empty() || assignment.service_generation > 0);
    debug_assert!(!issues.is_empty() || assignment.fencing_token > 0);
    issues
}

pub(super) fn validate_assignment_token(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl VecSink<AssignmentIssue>,
) {
    if value.is_empty() {
        issues.push_item(AssignmentIssue::EmptyField(field.0));
    } else if value.len() > MAX_MEMBERSHIP_TEXT_BYTES || !crate::fabric::valid_fabric_token(value) {
        issues.push_item(AssignmentIssue::MalformedToken(field.0));
    }
}

pub(super) fn validate_assignment_ref(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl VecSink<AssignmentIssue>,
) {
    if !crate::fabric::valid_blake3_ref(value) {
        issues.push_item(AssignmentIssue::MalformedRef(field.0));
    }
}
