use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod backtrack;
mod diagnosis;
mod pool;

/// Placement search strategy. `Orderings` is the previous search, kept only as a test reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum SearchOrder {
    /// Each candidate set once, after the distinct anti-affinity value pre-check.
    Sets,
    /// Every ordering of every candidate set, without the pre-check.
    #[cfg(test)]
    Orderings,
}

/// The first selection the degraded-budget passes found, or the last pass's partial selection.
struct PassesOutcome {
    selection: Option<(Vec<pool::PlacementCandidate>, bool)>,
    partial_selection: Vec<String>,
}

// r[impl molten.fabric_membership.placement]
fn plan_placement_with(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
    order: SearchOrder,
) -> Result<PlacementOutcome, Vec<MembershipIssue>> {
    let mut issues = pool::validate_placement_request(admitted, request);
    let observations = match reduce_failure_observations(
        admitted,
        &request.detector_profiles,
        &request.failure_observations,
        request.now_ticks,
    ) {
        Ok(observations) => observations,
        Err(mut observation_issues) => {
            issues.append(&mut observation_issues);
            alloc::collections::BTreeMap::new()
        }
    };
    let mut residual = pool::initial_residual_capacity(admitted, &request.current_reservations, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    if !request.conflicting_view_refs.is_empty() {
        return Ok(PlacementOutcome::Unsatisfied(UnsatisfiedPlacement {
            view_id: admitted.view.view_id.clone(),
            policy_ref: request.requirements.policy_ref.clone(),
            constraints: vec![UnsatisfiedConstraint {
                kind: UnsatisfiedConstraintKind::ConflictingViews,
                subject: admitted.profile.authority_scope.clone(),
                detail: "unreconciled membership views cannot be promoted to one authoritative view".to_string(),
            }],
            partial_selection: Vec::new(),
        }));
    }

    let candidates = pool::eligible_candidates(admitted, request, &observations, &residual);
    let passes = search_passes(admitted, request, &candidates, &mut residual, order)?;
    let Some((selected, is_degraded)) = passes.selection else {
        let constraints = diagnosis::explain_unsatisfied(admitted, request, &observations, &residual, &candidates);
        return Ok(PlacementOutcome::Unsatisfied(UnsatisfiedPlacement {
            view_id: admitted.view.view_id.clone(),
            policy_ref: request.requirements.policy_ref.clone(),
            constraints,
            partial_selection: passes.partial_selection,
        }));
    };
    debug_assert_eq!(u32::try_from(selected.len()).ok(), Some(request.requirements.replica_count));
    debug_assert!(request.conflicting_view_refs.is_empty());
    Ok(planned_outcome(admitted, request, &selected, residual, is_degraded))
}

/// Degraded candidates are a fallback only: each pass admits at most `degraded_budget` degraded
/// replicas, starting with none, so the first plan found uses the fewest degraded nodes. A pass
/// whose budget cannot supply enough distinct anti-affinity values is skipped without search,
/// and a non-final pass that exhausts its step bound falls through, so the fallback is always
/// reached; only the final, unrestricted pass reports `SearchLimitExceeded`.
fn search_passes(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
    candidates: &[pool::PlacementCandidate],
    residual: &mut alloc::collections::BTreeMap<String, ResourceAmount>,
    order: SearchOrder,
) -> Result<PassesOutcome, Vec<MembershipIssue>> {
    // The number of degraded candidates, capped at the requested replica count.
    let max_degraded = (0..request.requirements.replica_count)
        .zip(candidates.iter().filter(|candidate| candidate.degraded))
        .fold(0_u32, |count, _| count.saturating_add(1));
    let mut partial_selection = Vec::new();
    for degraded_budget in 0..=max_degraded {
        let is_final_pass = degraded_budget == max_degraded;
        // A pass stopped by its step bound may leave partial deductions; each pass starts clean.
        let pass_start = residual.clone();
        let mut search = backtrack::PlacementSearch::new(admitted, request, candidates, residual, degraded_budget);
        let searched = match order {
            SearchOrder::Sets => {
                if search.has_anti_affinity_values() {
                    search.search(order)
                } else {
                    Ok(false)
                }
            }
            #[cfg(test)]
            SearchOrder::Orderings => search.search(order),
        };
        let is_found = match searched {
            Ok(is_found) => is_found,
            Err(issues) if !is_final_pass && issues == [MembershipIssue::SearchLimitExceeded] => false,
            Err(issues) => return Err(issues),
        };
        if is_found {
            debug_assert!(search.selected_degraded <= degraded_budget);
            return Ok(PassesOutcome {
                selection: Some((search.selected, search.selected_degraded > 0)),
                partial_selection,
            });
        }
        partial_selection = search.selected.iter().map(|candidate| candidate.node_id.clone()).collect();
        drop(search);
        *residual = pass_start;
    }
    debug_assert!(max_degraded <= request.requirements.replica_count);
    Ok(PassesOutcome {
        selection: None,
        partial_selection,
    })
}

fn planned_outcome(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
    selected: &[pool::PlacementCandidate],
    residual: alloc::collections::BTreeMap<String, ResourceAmount>,
    is_degraded: bool,
) -> PlacementOutcome {
    let roles: Vec<_> = selected
        .iter()
        .zip(0_u32..)
        .map(|(candidate, role_ordinal)| PlannedRole {
            role_ordinal,
            node_id: candidate.node_id.clone(),
            descriptor_ref: candidate.descriptor_ref.clone(),
            resources: request.requirements.per_replica,
            preference_score: candidate.preference_score,
            reasons: candidate.reasons.clone(),
        })
        .collect();
    debug_assert_eq!(roles.len(), selected.len());
    debug_assert_eq!(u32::try_from(roles.len()).ok(), Some(request.requirements.replica_count));
    PlacementOutcome::Planned(PlacementPlan {
        schema: PLACEMENT_PLAN_SCHEMA.to_string(),
        view_id: admitted.view.view_id.clone(),
        view_epoch: admitted.view.epoch,
        source_profile_ref: admitted.profile.profile_ref.clone(),
        policy_ref: request.requirements.policy_ref.clone(),
        roles,
        residual_capacity: residual,
        degraded: is_degraded,
        advisory_only: true,
    })
}

// r[impl molten.fabric_membership.placement]
pub fn plan_placement(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
) -> Result<PlacementOutcome, Vec<MembershipIssue>> {
    plan_placement_with(admitted, request, SearchOrder::Sets)
}

#[cfg(test)]
pub(super) fn plan_placement_by_orderings(
    admitted: &AdmittedMembershipView,
    request: &PlacementRequest,
) -> Result<PlacementOutcome, Vec<MembershipIssue>> {
    plan_placement_with(admitted, request, SearchOrder::Orderings)
}
