use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone)]
pub(super) struct PlacementCandidate {
    pub(super) node_id: String,
    pub(super) descriptor_ref: String,
    pub(super) preference_score: u64,
    /// A `Suspected` or `Unavailable` failure observation was accepted for this node.
    pub(super) degraded: bool,
    pub(super) reasons: Vec<String>,
}

pub(super) fn validate_placement_request(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
) -> Vec<MembershipIssue> {
    let mut issues = Vec::new();
    let requirements = &request.requirements;
    for (field, value) in [
        ("extension-id", requirements.extension_id.as_str()),
        ("service-id", requirements.service_id.as_str()),
        ("role-kind", requirements.role_kind.as_str()),
    ] {
        validate_token(crate::shared::FieldTag(field), value, &mut issues);
    }
    validate_ref(crate::shared::FieldTag("placement-policy-ref"), &requirements.policy_ref, &mut issues);
    if requirements.replica_count == 0 || requirements.replica_count > MAX_PLACEMENT_REPLICAS {
        issues.push(MembershipIssue::ReplicaLimitExceeded);
    }
    validate_sorted_tokens("required-features", &requirements.required_features, &mut issues);
    validate_sorted_tokens("anti-affinity-label-keys", &requirements.anti_affinity_label_keys, &mut issues);
    if !strictly_ordered_by(&requirements.required_labels, |constraint| constraint.key.as_str()) {
        issues.push(MembershipIssue::DuplicateValue("required-label-key"));
    }
    for constraint in &requirements.required_labels {
        validate_token(crate::shared::FieldTag("required-label-key"), &constraint.key, &mut issues);
        if let Some(value) = &constraint.value {
            validate_token(crate::shared::FieldTag("required-label-value"), value, &mut issues);
        }
    }
    if !requirements
        .preferred_labels
        .windows(ADJACENT_PAIR_WIDTH)
        .all(|pair| (&pair[0].key, &pair[0].value) < (&pair[1].key, &pair[1].value))
    {
        issues.push(MembershipIssue::DuplicateValue("preferred-label-key-value"));
    }
    for preference in &requirements.preferred_labels {
        validate_token(crate::shared::FieldTag("preferred-label-key"), &preference.key, &mut issues);
        validate_token(crate::shared::FieldTag("preferred-label-value"), &preference.value, &mut issues);
    }
    validate_current_assignments(admitted, &request.current_assignments, &mut issues);
    if request.tie_break_order.len() != admitted.view.members.len()
        || !same_unique_values(
            request.tie_break_order.iter().map(String::as_str),
            admitted.view.members.iter().map(|member| member.node_id.as_str()),
        )
    {
        issues.push(MembershipIssue::DuplicateValue("tie-break-order-or-membership-mismatch"));
    }
    if request.conflicting_view_refs.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push(MembershipIssue::CollectionLimitExceeded("conflicting-view-refs"));
    }
    for view_ref in &request.conflicting_view_refs {
        validate_ref(crate::shared::FieldTag("conflicting-view-ref"), view_ref, &mut issues);
    }
    debug_assert!(!issues.is_empty() || request.tie_break_order.len() == admitted.view.members.len());
    debug_assert!(!issues.is_empty() || requirements.replica_count > 0);
    issues
}

fn validate_current_assignments(
    admitted: &AdmittedMembershipView,
    assignments: &[CurrentRoleAssignment],
    issues: &mut Vec<MembershipIssue>,
) {
    let before = issues.len();
    if assignments.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push(MembershipIssue::CollectionLimitExceeded("current-assignments"));
    }
    let mut assignment_refs = alloc::collections::BTreeSet::new();
    for assignment in assignments {
        validate_ref(crate::shared::FieldTag("current-assignment-ref"), &assignment.assignment_ref, issues);
        validate_token(crate::shared::FieldTag("current-assignment-service-id"), &assignment.service_id, issues);
        validate_token(crate::shared::FieldTag("current-assignment-role-kind"), &assignment.role_kind, issues);
        if !assignment_refs.insert(assignment.assignment_ref.as_str()) {
            issues.push(MembershipIssue::DuplicateValue("current-assignment-ref"));
        }
        if assignment.assignment_epoch == 0 {
            issues.push(MembershipIssue::ZeroEpoch);
        }
        if !admitted.descriptors.contains_key(&assignment.node_id) {
            issues.push(MembershipIssue::CurrentAssignmentUnknownNode(assignment.node_id.clone()));
        }
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(assignment_refs.len() <= assignments.len());
}

pub(super) fn initial_residual_capacity(
    admitted: &AdmittedMembershipView,
    reservations: &[CapacityReservation],
    issues: &mut impl VecSink<MembershipIssue>,
) -> alloc::collections::BTreeMap<String, ResourceAmount> {
    let mut residual = admitted
        .descriptors
        .iter()
        .map(|(node_id, descriptor)| (node_id.clone(), descriptor.capacity))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    if reservations.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("capacity-reservations"));
    }
    let mut refs = alloc::collections::BTreeSet::new();
    for reservation in reservations.iter().filter(|reservation| !reservation.released) {
        validate_ref(crate::shared::FieldTag("reservation-ref"), &reservation.reservation_ref, issues);
        if !refs.insert(reservation.reservation_ref.as_str()) {
            issues.push_item(MembershipIssue::DuplicateValue("reservation-ref"));
        }
        let Some(available) = residual.get_mut(&reservation.node_id) else {
            issues.push_item(MembershipIssue::ReservationUnknownNode(reservation.node_id.clone()));
            continue;
        };
        match available.checked_sub(reservation.resources) {
            Some(next) => *available = next,
            None => issues.push_item(MembershipIssue::ReservationExceedsCapacity(reservation.node_id.clone())),
        }
    }
    debug_assert_eq!(residual.len(), admitted.descriptors.len());
    debug_assert!(refs.len() <= reservations.len());
    residual
}

pub(super) fn eligible_candidates(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
    observations: &alloc::collections::BTreeMap<String, ReducedFailureObservation>,
    residual: &alloc::collections::BTreeMap<String, ResourceAmount>,
) -> Vec<PlacementCandidate> {
    let tie_rank = request
        .tie_break_order
        .iter()
        .enumerate()
        .map(|(rank, node_id)| (node_id.as_str(), rank))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let mut candidates = Vec::with_capacity(admitted.view.members.len());
    for member in &admitted.view.members {
        let Some(descriptor) = admitted.descriptors.get(&member.node_id) else {
            continue;
        };
        let Some(available) = residual.get(&member.node_id) else {
            continue;
        };
        if !available.fits(request.requirements.per_replica)
            || !super::diagnosis::required_features_match(descriptor, &request.requirements.required_features)
            || !super::diagnosis::required_labels_match(descriptor, &request.requirements.required_labels)
        {
            continue;
        }
        let failure_class = observations.get(&member.node_id).map(|observation| observation.class);
        let is_failure_avoided =
            matches!(failure_class, Some(FailureObservationClass::Suspected | FailureObservationClass::Unavailable));
        if request.requirements.avoid_suspected && is_failure_avoided && !request.requirements.allow_degraded {
            continue;
        }
        let preference_score = score_preferred_labels(descriptor, &request.requirements.preferred_labels);
        candidates.push(PlacementCandidate {
            node_id: member.node_id.clone(),
            descriptor_ref: member.descriptor_ref.clone(),
            preference_score,
            degraded: is_failure_avoided,
            reasons: candidate_reasons(preference_score, failure_class),
        });
    }
    // Healthy nodes rank strictly ahead of degraded ones regardless of preference score.
    candidates.sort_by(|left, right| {
        left.degraded
            .cmp(&right.degraded)
            .then_with(|| right.preference_score.cmp(&left.preference_score))
            .then_with(|| tie_rank.get(left.node_id.as_str()).cmp(&tie_rank.get(right.node_id.as_str())))
            .then_with(|| left.node_id.cmp(&right.node_id))
    });
    debug_assert!(candidates.len() <= admitted.view.members.len());
    debug_assert!(candidates.windows(2).all(|pair| pair[0].degraded <= pair[1].degraded));
    candidates
}

fn candidate_reasons(preference_score: u64, failure_class: Option<FailureObservationClass>) -> Vec<String> {
    let mut reasons = vec![
        "membership-and-descriptor-admitted".to_string(),
        "capacity-available".to_string(),
    ];
    if preference_score > 0 {
        reasons.push("preferred-locality-matched".to_string());
    }
    if matches!(failure_class, Some(FailureObservationClass::Suspected | FailureObservationClass::Unavailable)) {
        reasons.push("degraded-failure-observation-accepted".to_string());
    }
    reasons
}

fn score_preferred_labels(descriptor: &NodeDescriptor, preferred_labels: &[PreferredLabel]) -> u64 {
    preferred_labels
        .iter()
        .filter(|preference| {
            descriptor
                .label(&preference.key)
                .is_some_and(|label| label.value == preference.value && label.authority >= preference.minimum_authority)
        })
        .map(|preference| u64::from(preference.weight))
        .sum()
}
