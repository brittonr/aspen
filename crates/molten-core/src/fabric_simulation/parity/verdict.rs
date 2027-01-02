use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_simulation.live_differential]
// r[impl molten.fabric_simulation.differential_results]
pub fn evaluate_live_differential(
    workload: &LiveWorkload,
    simulated: &[Option<OutcomeClass>],
    live: &[Option<OutcomeClass>],
) -> LiveDifferentialDecision {
    let mut incomplete = Vec::with_capacity(workload.steps.len());
    let mut divergences = Vec::with_capacity(workload.steps.len());
    for (step, declared) in workload.steps.iter().enumerate() {
        let simulated_class = simulated.get(step).copied().flatten();
        let live_class = live.get(step).copied().flatten();
        let Some((simulated_class, live_class)) =
            comparable_classes(step, simulated_class, live_class, &mut incomplete)
        else {
            continue;
        };
        // r[impl molten.fabric_simulation.collision_free_workload_and_complete_comparison]
        if !declared.permitted.contains(&live_class) || !declared.permitted.contains(&simulated_class) {
            return LiveDifferentialDecision::Failure {
                outcome: UnpermittedOutcome {
                    step,
                    simulated: simulated_class,
                    live: live_class,
                },
            };
        }
        if simulated_class != live_class {
            divergences.push(PermittedDivergence {
                step,
                simulated: simulated_class,
                live: live_class,
            });
        }
    }
    if !incomplete.is_empty() {
        return LiveDifferentialDecision::Incomplete {
            incomplete,
            divergences,
        };
    }
    let ordering = ordering_divergences(workload, simulated, live);
    if !divergences.is_empty() || !ordering.is_empty() {
        return LiveDifferentialDecision::PermittedDivergence { divergences, ordering };
    }
    debug_assert!(incomplete.is_empty() && divergences.is_empty());
    debug_assert!(ordering.is_empty());
    LiveDifferentialDecision::Agreement {
        steps: workload.steps.len(),
    }
}

/// The classes both sides produced for one step, or `None` after recording why the
/// step cannot be compared.
fn comparable_classes(
    step: usize,
    simulated_class: Option<OutcomeClass>,
    live_class: Option<OutcomeClass>,
    incomplete: &mut Vec<IncompleteStep>,
) -> Option<(OutcomeClass, OutcomeClass)> {
    let before = incomplete.len();
    let is_live_unsupported = live_class == Some(OutcomeClass::Unsupported);
    let is_simulated_unsupported = simulated_class == Some(OutcomeClass::Unsupported);
    if is_live_unsupported {
        incomplete.push(IncompleteStep {
            step,
            side: DifferentialSide::Live,
            reason: IncompleteReason::Unsupported,
        });
    }
    if is_simulated_unsupported {
        incomplete.push(IncompleteStep {
            step,
            side: DifferentialSide::Simulated,
            reason: IncompleteReason::Unsupported,
        });
    }
    if is_live_unsupported || is_simulated_unsupported {
        debug_assert!(incomplete.len() > before);
        return None;
    }
    let (Some(simulated_class), Some(live_class)) = (simulated_class, live_class) else {
        incomplete.push(IncompleteStep {
            step,
            side: if simulated_class.is_none() {
                DifferentialSide::Simulated
            } else {
                DifferentialSide::Live
            },
            reason: if simulated_class.is_none() && live_class.is_none() {
                IncompleteReason::AdapterUnavailable
            } else {
                IncompleteReason::NotExecuted
            },
        });
        return None;
    };
    debug_assert_eq!(incomplete.len(), before);
    Some((simulated_class, live_class))
}

fn ordering_divergences(
    workload: &LiveWorkload,
    simulated: &[Option<OutcomeClass>],
    live: &[Option<OutcomeClass>],
) -> Vec<OrderingDivergence> {
    let mut keys: alloc::collections::BTreeMap<&str, (Vec<OutcomeClass>, Vec<OutcomeClass>)> =
        alloc::collections::BTreeMap::new();
    for (step, declared) in workload.steps.iter().enumerate() {
        let Some(key) = declared.ordering_key.as_deref() else {
            continue;
        };
        let Some(simulated_class) = simulated.get(step).copied().flatten() else {
            continue;
        };
        let Some(live_class) = live.get(step).copied().flatten() else {
            continue;
        };
        let entry = keys.entry(key).or_default();
        entry.0.push(simulated_class);
        entry.1.push(live_class);
    }
    let divergences: Vec<_> = keys
        .into_iter()
        .filter(|(_, (simulated, live))| simulated != live)
        .map(|(key, (simulated, live))| OrderingDivergence {
            key: key.to_string(),
            simulated,
            live,
        })
        .collect();
    debug_assert!(divergences.len() <= workload.steps.len());
    debug_assert!(divergences.iter().all(|item| item.simulated != item.live));
    divergences
}
