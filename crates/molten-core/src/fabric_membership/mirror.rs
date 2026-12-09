use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One membership provider's admitted view, reduced failure observations, and capacity
/// reservations, as compared by `validate_provider_parity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderProjection<'a> {
    pub view: &'a AdmittedMembershipView,
    pub observations: &'a alloc::collections::BTreeMap<String, ReducedFailureObservation>,
    pub reservations: &'a [CapacityReservation],
}

// r[impl molten.fabric_membership.live_sim_parity]
pub fn validate_provider_parity(
    live: &ProviderProjection<'_>,
    simulated: &ProviderProjection<'_>,
) -> Result<(), Vec<MembershipIssue>> {
    let mut issues = Vec::new();
    if !provider_view_contract_equal(live.view, simulated.view) {
        issues.push(MembershipIssue::ProviderParityMismatch("membership-view"));
    }
    if live.view.descriptors != simulated.view.descriptors {
        issues.push(MembershipIssue::ProviderParityMismatch("node-descriptors"));
    }
    if !provider_observations_equal(live.observations, simulated.observations) {
        issues.push(MembershipIssue::ProviderParityMismatch("failure-observations"));
    }
    if !provider_reservations_equal(live.reservations, simulated.reservations) {
        issues.push(MembershipIssue::ProviderParityMismatch("resource-reservations"));
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

fn provider_view_contract_equal(left: &AdmittedMembershipView, right: &AdmittedMembershipView) -> bool {
    left.view.schema == right.view.schema
        && left.view.view_id == right.view.view_id
        && left.view.epoch == right.view.epoch
        && left.view.eligibility_policy_ref == right.view.eligibility_policy_ref
        && left.view.observed_at_ticks == right.view.observed_at_ticks
        && left.view.valid_until_ticks == right.view.valid_until_ticks
        && left.view.members == right.view.members
        && left.profile.max_view_age_ticks == right.profile.max_view_age_ticks
        && left.profile.non_claims == right.profile.non_claims
}

fn provider_observations_equal(
    left: &alloc::collections::BTreeMap<String, ReducedFailureObservation>,
    right: &alloc::collections::BTreeMap<String, ReducedFailureObservation>,
) -> bool {
    left.len() == right.len()
        && left.iter().all(|(subject, observation)| {
            right.get(subject).is_some_and(|other| {
                observation.subject_node_id == other.subject_node_id
                    && observation.class == other.class
                    && observation.observed_at_ticks == other.observed_at_ticks
            })
        })
}

fn provider_reservations_equal(left: &[CapacityReservation], right: &[CapacityReservation]) -> bool {
    let mut left = left
        .iter()
        .map(|reservation| {
            (
                reservation.node_id.as_str(),
                reservation.assignment_epoch,
                reservation.released,
                reservation.resources,
            )
        })
        .collect::<Vec<_>>();
    let mut right = right
        .iter()
        .map(|reservation| {
            (
                reservation.node_id.as_str(),
                reservation.assignment_epoch,
                reservation.released,
                reservation.resources,
            )
        })
        .collect::<Vec<_>>();
    left.sort_unstable();
    right.sort_unstable();
    left == right
}
