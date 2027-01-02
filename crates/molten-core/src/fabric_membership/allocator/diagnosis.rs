use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn explain_unsatisfied(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
    observations: &alloc::collections::BTreeMap<String, ReducedFailureObservation>,
    residual: &alloc::collections::BTreeMap<String, ResourceAmount>,
    candidates: &[super::pool::PlacementCandidate],
) -> Vec<UnsatisfiedConstraint> {
    let mut constraints = Vec::new();
    let is_below_replicas = match u32::try_from(candidates.len()) {
        Ok(count) => count < request.requirements.replica_count,
        Err(_) => false,
    };
    if is_below_replicas {
        constraints.push(UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::InsufficientEligibleNodes,
            subject: request.requirements.role_kind.clone(),
            detail: "eligible candidate count is below requested replicas".to_string(),
        });
    }
    if !admitted.descriptors.values().any(|descriptor| {
        residual
            .get(&descriptor.node_id)
            .is_some_and(|capacity| capacity.fits(request.requirements.per_replica))
    }) {
        constraints.push(UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::InsufficientCapacity,
            subject: request.requirements.role_kind.clone(),
            detail: "no member has residual per-replica capacity".to_string(),
        });
    }
    constraints.extend(missing_label_constraints(admitted, request));
    constraints.extend(missing_feature_constraints(admitted, request));
    if request.requirements.avoid_suspected
        && observations.values().any(|observation| {
            matches!(observation.class, FailureObservationClass::Suspected | FailureObservationClass::Unavailable)
        })
    {
        constraints.push(UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::FailurePolicy,
            subject: request.requirements.role_kind.clone(),
            detail: "failure policy excludes one or more otherwise eligible nodes".to_string(),
        });
    }
    if !request.requirements.anti_affinity_label_keys.is_empty() {
        constraints.push(UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::AntiAffinity,
            subject: request.requirements.anti_affinity_label_keys.join(","),
            detail: "no deterministic selection satisfies every anti-affinity key".to_string(),
        });
    }
    if constraints.is_empty() {
        constraints.push(UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::InsufficientEligibleNodes,
            subject: request.requirements.role_kind.clone(),
            detail: "combined hard constraints are unsatisfied".to_string(),
        });
    }
    debug_assert!(!constraints.is_empty());
    debug_assert!(
        !is_below_replicas
            || constraints.iter().any(|c| c.kind == UnsatisfiedConstraintKind::InsufficientEligibleNodes)
    );
    constraints
}

pub(super) fn required_features_match(descriptor: &NodeDescriptor, required: &[String]) -> bool {
    required.iter().all(|feature| descriptor.runtime_features.binary_search(feature).is_ok())
}

pub(super) fn required_labels_match(descriptor: &NodeDescriptor, required: &[HardLabelConstraint]) -> bool {
    required.iter().all(|constraint| label_constraint_matches(descriptor, constraint))
}

fn label_constraint_matches(descriptor: &NodeDescriptor, constraint: &HardLabelConstraint) -> bool {
    descriptor.label(&constraint.key).is_some_and(|label| {
        label.authority >= constraint.minimum_authority
            && constraint.value.as_ref().is_none_or(|value| label.value == *value)
    })
}

/// Required labels that no admitted descriptor satisfies, in requirement order.
fn missing_label_constraints<'a>(
    admitted: &'a AdmittedMembershipView,
    request: &'a PlacementRequest,
) -> impl Iterator<Item = UnsatisfiedConstraint> + 'a {
    request
        .requirements
        .required_labels
        .iter()
        .filter(|constraint| {
            !admitted.descriptors.values().any(|descriptor| label_constraint_matches(descriptor, constraint))
        })
        .map(|constraint| UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::RequiredLabel,
            subject: constraint.key.clone(),
            detail: "no admitted descriptor satisfies the required label authority and value".to_string(),
        })
}

/// Required runtime features that no admitted descriptor declares, in requirement order.
fn missing_feature_constraints<'a>(
    admitted: &'a AdmittedMembershipView,
    request: &'a PlacementRequest,
) -> impl Iterator<Item = UnsatisfiedConstraint> + 'a {
    request
        .requirements
        .required_features
        .iter()
        .filter(|feature| {
            !admitted
                .descriptors
                .values()
                .any(|descriptor| descriptor.runtime_features.binary_search(feature).is_ok())
        })
        .map(|feature| UnsatisfiedConstraint {
            kind: UnsatisfiedConstraintKind::RequiredFeature,
            subject: feature.clone(),
            detail: "no admitted descriptor declares the required runtime feature".to_string(),
        })
}
