use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The extension-owned meaning of a protocol's projections.
///
/// The extension names its local rules and checks one participant's step from
/// its previous projection to the next. The check reads projection values
/// only; it never calls the transition under test.
pub trait ProtocolSemantics {
    /// The local rules of a service, in a stable order.
    fn local_rules(&self, service: &str) -> &'static [&'static str];

    /// The rules the step from `previous` to `next` violates.
    fn check_local(&self, previous: Option<&ProtocolProjection>, next: &ProtocolProjection) -> Vec<&'static str>;
}

/// The first observed failure of a rule, kept even when later projections agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureWitness {
    pub run_sequence: u64,
    pub participant: String,
    pub scheduler_choice_ref: String,
    pub projection_ref: String,
    /// The other side of a pairwise, cohort, or durability disagreement.
    pub other_projection_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OracleVerdict {
    Pass,
    Fail(FailureWitness),
    /// Required observations are missing; neither pass nor fail.
    Incomplete,
    /// The facts the rule needs do not exist in this cohort.
    NotEvaluated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyResult {
    pub level: SafetyLevel,
    pub service: String,
    pub rule: String,
    pub verdict: OracleVerdict,
}

/// Evaluate every safety level a profile selects over one cohort.
///
/// Projections are visited in run order and the earliest failure of each rule
/// is kept. An incomplete cohort cannot pass: a rule with no failure reports
/// incomplete instead.
// r[impl molten.fabric_simulation.protocol_safety]
// r[impl molten.fabric_simulation.oracle_independence]
pub fn evaluate_safety(
    profile: &ProtocolOracleProfile,
    cohort: &ProtocolCohort,
    semantics: &dyn ProtocolSemantics,
) -> Vec<SafetyResult> {
    let mut results = Vec::with_capacity(profile.services.len().saturating_mul(4));
    for service in &profile.services {
        for level in &service.safety {
            match level {
                SafetyLevel::Local => {
                    for rule in semantics.local_rules(&service.service) {
                        results.push(result(service, *level, rule, local_failure(cohort, service, rule, semantics)));
                    }
                }
                SafetyLevel::Pairwise | SafetyLevel::Cohort => {
                    results.push(result(
                        service,
                        *level,
                        level_rule(*level),
                        agreement(profile, cohort, service, *level),
                    ));
                }
                SafetyLevel::Durability => {
                    results.push(result(service, *level, level_rule(*level), durability(cohort, service)));
                }
            }
        }
    }
    if !cohort.is_complete() {
        for item in &mut results {
            if item.verdict == OracleVerdict::Pass {
                item.verdict = OracleVerdict::Incomplete;
            }
        }
    }
    debug_assert!(cohort.is_complete() || results.iter().all(|item| item.verdict != OracleVerdict::Pass));
    debug_assert!(
        results.len()
            >= profile
                .services
                .iter()
                .map(|s| s.safety.len())
                .sum::<usize>()
                .saturating_sub(profile.services.len())
    );
    results
}

const fn level_rule(level: SafetyLevel) -> &'static str {
    match level {
        SafetyLevel::Local => "local",
        SafetyLevel::Pairwise => "pairwise-agreement",
        SafetyLevel::Cohort => "cohort-agreement",
        SafetyLevel::Durability => "recovered-state-matches-durable-state",
    }
}

fn result(service: &ServiceProfile, level: SafetyLevel, rule: &str, verdict: OracleVerdict) -> SafetyResult {
    SafetyResult {
        level,
        service: service.service.clone(),
        rule: rule.to_owned(),
        verdict,
    }
}

fn witness(admitted: &AdmittedProjection, other: Option<&AdmittedProjection>) -> FailureWitness {
    FailureWitness {
        run_sequence: admitted.projection.run_sequence,
        participant: admitted.projection.participant.clone(),
        scheduler_choice_ref: admitted.projection.scheduler_choice_ref.clone(),
        projection_ref: admitted.projection_ref.clone(),
        other_projection_ref: other.map(|other| other.projection_ref.clone()),
    }
}

fn local_failure(
    cohort: &ProtocolCohort,
    service: &ServiceProfile,
    rule: &str,
    semantics: &dyn ProtocolSemantics,
) -> OracleVerdict {
    let in_service = cohort.projections.iter().filter(|admitted| admitted.projection.service == service.service);
    // One slot per participant exists before the walk, so the walk never grows the table.
    let mut previous = in_service
        .clone()
        .map(|admitted| (admitted.projection.participant.as_str(), None))
        .collect::<alloc::collections::BTreeMap<&str, Option<&ProtocolProjection>>>();
    let mut is_evaluated = false;
    for admitted in in_service {
        let Some(slot) = previous.get_mut(admitted.projection.participant.as_str()) else {
            continue;
        };
        is_evaluated = true;
        if semantics.check_local(*slot, &admitted.projection).contains(&rule) {
            return OracleVerdict::Fail(witness(admitted, None));
        }
        *slot = Some(&admitted.projection);
    }
    debug_assert_eq!(is_evaluated, !previous.is_empty());
    debug_assert!(previous.values().all(Option::is_some));
    if is_evaluated {
        OracleVerdict::Pass
    } else {
        OracleVerdict::NotEvaluated
    }
}

/// Participants of one service must agree at every shared logical position:
/// each participant's first projection at a position must match the first
/// participant's.
fn agreement(
    profile: &ProtocolOracleProfile,
    cohort: &ProtocolCohort,
    service: &ServiceProfile,
    level: SafetyLevel,
) -> OracleVerdict {
    let in_service = cohort.projections.iter().filter(|admitted| admitted.projection.service == service.service);
    // One slot per logical position exists before the walk, so the walk never grows the table.
    let mut first_at_position = in_service
        .clone()
        .map(|admitted| (admitted.projection.logical_position, None))
        .collect::<alloc::collections::BTreeMap<u64, Option<&AdmittedProjection>>>();
    let mut seen = alloc::collections::BTreeSet::<(u64, &str)>::new();
    let mut is_compared = false;
    for admitted in in_service {
        let position = admitted.projection.logical_position;
        if !seen.insert((position, admitted.projection.participant.as_str())) {
            continue;
        }
        let Some(slot) = first_at_position.get_mut(&position) else {
            continue;
        };
        let Some(first) = *slot else {
            *slot = Some(admitted);
            continue;
        };
        is_compared = true;
        let is_physical = service.physical_layout == PhysicalLayout::CanonicalPhysical;
        let is_disagreement = first.projection.state_ref != admitted.projection.state_ref
            || (is_physical && first.projection.physical_ref != admitted.projection.physical_ref);
        if is_disagreement {
            return OracleVerdict::Fail(witness(admitted, Some(first)));
        }
    }
    if level == SafetyLevel::Cohort {
        let required = profile
            .participants
            .iter()
            .filter(|participant| participant.service == service.service && participant.is_required)
            .count();
        let is_partial = first_at_position
            .keys()
            .any(|position| seen.iter().filter(|(seen_position, _)| seen_position == position).count() < required);
        if is_partial {
            return OracleVerdict::Incomplete;
        }
    }
    debug_assert!(seen.len() >= first_at_position.len());
    debug_assert!(first_at_position.values().all(Option::is_some));
    if is_compared {
        OracleVerdict::Pass
    } else {
        OracleVerdict::NotEvaluated
    }
}

/// A recovered projection must restore a state the participant actually held
/// at the same logical position before the recovery.
fn durability(cohort: &ProtocolCohort, service: &ServiceProfile) -> OracleVerdict {
    let mut held =
        alloc::collections::BTreeMap::<(&str, u64), (alloc::collections::BTreeSet<&str>, &AdmittedProjection)>::new();
    let mut is_compared = false;
    let mut is_missing_reference = false;
    for admitted in cohort.projections.iter().filter(|admitted| admitted.projection.service == service.service) {
        let key = (admitted.projection.participant.as_str(), admitted.projection.logical_position);
        if admitted.projection.durability == DurabilityFact::Recovered {
            match held.get(&key) {
                Some((states, latest)) => {
                    is_compared = true;
                    if !states.contains(admitted.projection.state_ref.as_str()) {
                        return OracleVerdict::Fail(witness(admitted, Some(latest)));
                    }
                }
                None => is_missing_reference = true,
            }
        }
        let entry = held.entry(key).or_insert_with(|| (alloc::collections::BTreeSet::new(), admitted));
        entry.0.insert(admitted.projection.state_ref.as_str());
        entry.1 = admitted;
    }
    debug_assert!(!(is_compared || is_missing_reference) || !held.is_empty());
    debug_assert!(held.values().all(|(states, _)| !states.is_empty()));
    if is_missing_reference {
        OracleVerdict::Incomplete
    } else if is_compared {
        OracleVerdict::Pass
    } else {
        OracleVerdict::NotEvaluated
    }
}
