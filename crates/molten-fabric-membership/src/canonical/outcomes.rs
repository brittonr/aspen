use super::*;

// r[impl molten.fabric_membership.placement]
// r[impl molten.fabric_membership.authority_separation]
// r[impl molten.fabric_membership.evidence]
pub fn placement_outcome(
    view: &View,
    request: &PlacementRequest,
) -> molten_node_host::error::Result<PlacementEnvelope> {
    let outcome =
        plan_placement(&view.admitted, request).map_err(|issues| validation_error("placement request", &issues))?;
    let outcome_value = placement_outcome_value(&outcome);
    let value = molten_preserves_shell::record(PLACEMENT_OUTCOME_RECORD, vec![
        molten_preserves_shell::string(PLACEMENT_PLAN_SCHEMA),
        field("view-ref", molten_preserves_shell::string(&view.view_ref)),
        field("view-id", molten_preserves_shell::string(&view.admitted.view.view_id)),
        field("view-epoch", molten_preserves_shell::u64_value(view.admitted.view.epoch)),
        field("policy-ref", molten_preserves_shell::string(&request.requirements.policy_ref)),
        field("role-requirements", role_requirements_value(&request.requirements)),
        field(
            "current-assignment-refs",
            sorted_strings_value(
                request.current_assignments.iter().map(|assignment| assignment.assignment_ref.as_str()),
            ),
        ),
        field(
            "reservation-refs",
            sorted_strings_value(
                request.current_reservations.iter().map(|reservation| reservation.reservation_ref.as_str()),
            ),
        ),
        field(
            "detector-profile-refs",
            sorted_strings_value(request.detector_profiles.iter().map(|profile| profile.profile_ref.as_str())),
        ),
        field(
            "failure-event-refs",
            sorted_strings_value(
                request
                    .failure_observations
                    .iter()
                    .flat_map(|observation| observation.supporting_event_refs.iter().map(String::as_str)),
            ),
        ),
        field("tie-break-order", strings_value(request.tie_break_order.iter().map(String::as_str))),
        field(
            "conflicting-view-refs",
            sorted_strings_value(request.conflicting_view_refs.iter().map(String::as_str)),
        ),
        field("outcome", outcome_value),
        checks(&[
            "pure-deterministic-plan",
            "tie-break-explicit",
            "capacity-residual-explicit",
            "failure-observation-not-authority",
            "plan-advisory-until-committed",
        ]),
    ]);
    let outcome_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!outcome_ref.is_empty());
    debug_assert!(!view.view_ref.is_empty());
    Ok(PlacementEnvelope {
        outcome_ref,
        outcome,
        value,
    })
}

/// The planned roles and residual capacity of a plan, or the unsatisfied constraints and partial
/// selection.
fn placement_outcome_value(outcome: &PlacementOutcome) -> preserves::IOValue {
    match outcome {
        PlacementOutcome::Planned(plan) => {
            let roles = plan
                .roles
                .iter()
                .map(|role| {
                    molten_preserves_shell::record("fabric-planned-role-v1", vec![
                        field("role-ordinal", molten_preserves_shell::u64_value(u64::from(role.role_ordinal))),
                        field("node-id", molten_preserves_shell::string(&role.node_id)),
                        field("descriptor-ref", molten_preserves_shell::string(&role.descriptor_ref)),
                        field("resources", resource_value(role.resources)),
                        field("preference-score", molten_preserves_shell::u64_value(role.preference_score)),
                        field("reasons", strings_value(role.reasons.iter().map(String::as_str))),
                    ])
                })
                .collect();
            let residual = plan
                .residual_capacity
                .iter()
                .map(|(node_id, resources)| {
                    molten_preserves_shell::record("fabric-residual-capacity-v1", vec![
                        molten_preserves_shell::string(node_id),
                        resource_value(*resources),
                    ])
                })
                .collect();
            molten_preserves_shell::record("fabric-placement-plan-v1", vec![
                field("schema", molten_preserves_shell::string(&plan.schema)),
                field("roles", molten_preserves_shell::sequence(roles)),
                field("residual-capacity", molten_preserves_shell::sequence(residual)),
                field(
                    "degraded",
                    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(plan.degraded)),
                ),
                field(
                    "advisory-only",
                    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(plan.advisory_only)),
                ),
            ])
        }
        PlacementOutcome::Unsatisfied(unsatisfied) => {
            let constraints = unsatisfied
                .constraints
                .iter()
                .map(|constraint| {
                    molten_preserves_shell::record("fabric-unsatisfied-constraint-v1", vec![
                        molten_preserves_shell::string(constraint.kind.as_str()),
                        molten_preserves_shell::string(&constraint.subject),
                        molten_preserves_shell::string(&constraint.detail),
                    ])
                })
                .collect();
            molten_preserves_shell::record("fabric-unsatisfied-placement-v1", vec![
                field("constraints", molten_preserves_shell::sequence(constraints)),
                field("partial-selection", strings_value(unsatisfied.partial_selection.iter().map(String::as_str))),
            ])
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignmentEvidence<'a> {
    pub intent_ref: &'a str,
    pub role_effect_ref: Option<&'a str>,
    pub persistence_ref: &'a str,
}

// r[impl molten.modularity.fabric_boundary.compatibility]
// r[impl molten.fabric_membership.recruitment]
// r[impl molten.fabric_membership.fencing]
// r[impl molten.fabric_membership.evidence]
pub fn assignment_transition(
    transition: &AssignmentTransition,
    evidence: AssignmentEvidence<'_>,
) -> molten_node_host::error::Result<AssignmentEnvelope> {
    let issues = validate_assignment(&transition.next);
    if !issues.is_empty() {
        return Err(validation_error("assignment transition", &issues));
    }
    validate_evidence_ref(molten_preserves_shell::FieldLabel("assignment intent"), evidence.intent_ref)?;
    if let Some(effect_ref) = evidence.role_effect_ref {
        validate_evidence_ref(molten_preserves_shell::FieldLabel("assignment role effect"), effect_ref)?;
    }
    validate_evidence_ref(molten_preserves_shell::FieldLabel("assignment persistence"), evidence.persistence_ref)?;
    let assignment = &transition.next;
    let value = molten_preserves_shell::record(ASSIGNMENT_TRANSITION_RECORD, vec![
        molten_preserves_shell::string(ROLE_ASSIGNMENT_SCHEMA),
        field("assignment-id", molten_preserves_shell::string(&assignment.assignment_id)),
        field("extension-id", molten_preserves_shell::string(&assignment.extension_id)),
        field("service-id", molten_preserves_shell::string(&assignment.service_id)),
        field("role-id", molten_preserves_shell::string(&assignment.role_id)),
        field("role-kind", molten_preserves_shell::string(&assignment.role_kind)),
        field("node-id", molten_preserves_shell::string(&assignment.node_id)),
        field("service-generation", molten_preserves_shell::u64_value(assignment.service_generation)),
        field("assignment-epoch", molten_preserves_shell::u64_value(assignment.assignment_epoch)),
        field("fencing-token", molten_preserves_shell::u64_value(assignment.fencing_token)),
        field("fencing-profile-ref", molten_preserves_shell::string(&assignment.fencing_profile_ref)),
        field("resource-reservation-ref", molten_preserves_shell::string(&assignment.resource_reservation_ref)),
        field("placement-plan-ref", molten_preserves_shell::string(&assignment.placement_plan_ref)),
        field("authority-ref", molten_preserves_shell::string(&assignment.authority_ref)),
        field("previous-state", molten_preserves_shell::string(transition.previous_state.as_str())),
        field("command", molten_preserves_shell::string(transition.kind.as_str())),
        field("next-state", molten_preserves_shell::string(assignment.state.as_str())),
        field(
            "uncertain-old-owner",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
                assignment.uncertain_old_owner,
            )),
        ),
        field("intent-ref", molten_preserves_shell::string(evidence.intent_ref)),
        field("role-effect-ref", optional_string(evidence.role_effect_ref)),
        field("persistence-ref", molten_preserves_shell::string(evidence.persistence_ref)),
        checks(&[
            "generation-and-epoch-fenced",
            "placement-plan-remains-separate",
            "assignment-authority-explicit",
            "role-effect-and-persistence-explicit",
        ]),
    ]);
    let transition_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!transition_ref.is_empty());
    debug_assert!(issues.is_empty());
    Ok(AssignmentEnvelope {
        transition_ref,
        transition: transition.clone(),
        intent_ref: evidence.intent_ref.to_string(),
        role_effect_ref: evidence.role_effect_ref.map(str::to_string),
        persistence_ref: evidence.persistence_ref.to_string(),
        value,
    })
}

// r[impl molten.fabric_membership.evidence]
pub fn status_readback(
    view: &View,
    assignments: &[(String, RoleAssignment)],
) -> molten_node_host::error::Result<StatusReadback> {
    if assignments.len() > MAX_MEMBERSHIP_ITEMS {
        return Err(molten_node_host::error::Failure::invalid_harness("membership readback assignment limit exceeded"));
    }
    let member_ids = view.admitted.view.members.iter().map(|member| member.node_id.clone()).collect::<Vec<_>>();
    let mut active_assignments = 0u64;
    let mut draining_assignments = 0u64;
    let mut uncertain_assignments = 0u64;
    let mut assignment_refs = Vec::with_capacity(assignments.len());
    for (assignment_ref, assignment) in assignments {
        validate_evidence_ref(molten_preserves_shell::FieldLabel("assignment readback"), assignment_ref)?;
        let issues = validate_assignment(assignment);
        if !issues.is_empty() {
            return Err(validation_error("assignment readback", &issues));
        }
        count_assignment_state(assignment.state, &mut active_assignments, &mut draining_assignments)?;
        if assignment.uncertain_old_owner {
            uncertain_assignments = checked_increment(uncertain_assignments)?;
        }
        assignment_refs.push(assignment_ref.clone());
    }
    assignment_refs.sort();
    let value = molten_preserves_shell::record(MEMBERSHIP_STATUS_RECORD, vec![
        molten_preserves_shell::string(MEMBERSHIP_EVIDENCE_SCHEMA),
        field("view-ref", molten_preserves_shell::string(&view.view_ref)),
        field("view-id", molten_preserves_shell::string(&view.admitted.view.view_id)),
        field("view-epoch", molten_preserves_shell::u64_value(view.admitted.view.epoch)),
        field("provider-kind", molten_preserves_shell::string(view.admitted.profile.provider_kind.as_str())),
        field("member-ids", strings_value(member_ids.iter().map(String::as_str))),
        field("active-assignments", molten_preserves_shell::u64_value(active_assignments)),
        field("draining-assignments", molten_preserves_shell::u64_value(draining_assignments)),
        field("uncertain-assignments", molten_preserves_shell::u64_value(uncertain_assignments)),
        field("assignment-refs", strings_value(assignment_refs.iter().map(String::as_str))),
        field("non-claims", strings_value(view.admitted.profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "bounded-aggregate-readback",
            "secrets-excluded",
            "authority-strength-preserved",
            "observations-not-promoted",
        ]),
    ]);
    let status_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(assignment_refs.len(), assignments.len());
    debug_assert!(!status_ref.is_empty());
    Ok(StatusReadback {
        status_ref,
        view_ref: view.view_ref.clone(),
        view_id: view.admitted.view.view_id.clone(),
        view_epoch: view.admitted.view.epoch,
        provider_kind: view.admitted.profile.provider_kind,
        member_ids,
        active_assignments,
        draining_assignments,
        uncertain_assignments,
        assignment_refs,
        non_claims: view.admitted.profile.non_claims.clone(),
        value,
    })
}

fn count_assignment_state(
    state: AssignmentState,
    active_assignments: &mut u64,
    draining_assignments: &mut u64,
) -> molten_node_host::error::Result<()> {
    match state {
        AssignmentState::Active => *active_assignments = checked_increment(*active_assignments)?,
        AssignmentState::Draining | AssignmentState::Replacing => {
            *draining_assignments = checked_increment(*draining_assignments)?;
        }
        AssignmentState::Proposed
        | AssignmentState::Reserved
        | AssignmentState::Assigned
        | AssignmentState::Acknowledged
        | AssignmentState::Released
        | AssignmentState::Failed
        | AssignmentState::Quarantined => {}
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionPlacementContext {
    pub(super) service_id: String,
    pub(super) generation: u64,
    pub(super) profile_id: String,
    pub(super) source_profile_ref: String,
    pub(super) bound_ports: Vec<String>,
}
