use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One observation of a named work counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterObservation {
    pub name: String,
    pub generation: u64,
    pub value: u64,
}

/// The final value of every declared counter in one run.
pub type CounterTotals = alloc::collections::BTreeMap<String, u64>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CounterIssue {
    UndeclaredCounter(String),
    /// A monotonic counter decreased without a reset its schema allows.
    Regression {
        name: String,
        previous: u64,
        value: u64,
    },
    /// The generation moved backwards.
    GenerationRegression(String),
}

/// Admit a run's counter observations in order.
///
/// Each counter is monotonic. It may restart only at a higher generation, and
/// only when its schema allows a generation reset.
// r[impl molten.fabric_simulation.protocol_cost]
pub fn admit_counters(
    schema: &[CounterSchema],
    observations: &[CounterObservation],
) -> Result<CounterTotals, Vec<CounterIssue>> {
    let mut issues = Vec::with_capacity(observations.len());
    // Only declared counters are tracked, so the schema bounds the table. Building it from the
    // schema in reverse keeps the first declaration of a repeated name, as a forward search finds it.
    let mut last = schema
        .iter()
        .rev()
        .map(|counter| (counter.name.as_str(), (counter, None)))
        .collect::<alloc::collections::BTreeMap<&str, (&CounterSchema, Option<(u64, u64)>)>>();
    for observation in observations {
        let Some((declared, previous)) = last.get_mut(observation.name.as_str()) else {
            issues.push(CounterIssue::UndeclaredCounter(observation.name.clone()));
            continue;
        };
        if let Some((generation, value)) = *previous {
            if observation.generation < generation {
                issues.push(CounterIssue::GenerationRegression(observation.name.clone()));
                continue;
            }
            let is_reset_allowed = declared.resets_on_generation && observation.generation > generation;
            if observation.value < value && !is_reset_allowed {
                issues.push(CounterIssue::Regression {
                    name: observation.name.clone(),
                    previous: value,
                    value: observation.value,
                });
                continue;
            }
        }
        *previous = Some((observation.generation, observation.value));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let totals: CounterTotals = last
        .into_iter()
        .filter_map(|(name, (_, previous))| previous.map(|(_, value)| (name.to_owned(), value)))
        .collect();
    debug_assert!(totals.len() <= schema.len());
    debug_assert!(totals.len() <= observations.len());
    Ok(totals)
}

/// The identities a counter comparison must share exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterCohort {
    pub world_ref: String,
    pub runtime_ref: String,
    pub scheduler_ref: String,
    pub workload_ref: String,
    pub fault_ref: String,
    pub counter_schema_ref: String,
    pub bounds_ref: String,
}

/// The exact difference of one counter between two runs of one cohort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterDelta {
    pub name: String,
    pub baseline: u64,
    pub candidate: u64,
    pub delta: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CounterComparisonIssue {
    /// The two runs differ in an identity the comparison binds.
    CohortMismatch(&'static str),
    /// A counter appears in one run only.
    CounterSetMismatch(String),
}

/// Compare the counters of two runs of one deterministic cohort.
///
/// The result is exact algorithmic work differences. It carries no latency,
/// throughput, capacity, or environment-independent performance claim.
// r[impl molten.fabric_simulation.protocol_cost]
pub fn compare_counters(
    baseline: (&CounterCohort, &CounterTotals),
    candidate: (&CounterCohort, &CounterTotals),
) -> Result<Vec<CounterDelta>, CounterComparisonIssue> {
    let (left, right) = (baseline.0, candidate.0);
    for (field, is_equal) in [
        ("world", left.world_ref == right.world_ref),
        ("runtime", left.runtime_ref == right.runtime_ref),
        ("scheduler", left.scheduler_ref == right.scheduler_ref),
        ("workload", left.workload_ref == right.workload_ref),
        ("faults", left.fault_ref == right.fault_ref),
        ("counter-schema", left.counter_schema_ref == right.counter_schema_ref),
        ("bounds", left.bounds_ref == right.bounds_ref),
    ] {
        if !is_equal {
            return Err(CounterComparisonIssue::CohortMismatch(field));
        }
    }
    if let Some(name) = baseline.1.keys().find(|name| !candidate.1.contains_key(*name)) {
        return Err(CounterComparisonIssue::CounterSetMismatch(name.clone()));
    }
    if let Some(name) = candidate.1.keys().find(|name| !baseline.1.contains_key(*name)) {
        return Err(CounterComparisonIssue::CounterSetMismatch(name.clone()));
    }
    let deltas: Vec<_> = baseline
        .1
        .iter()
        .zip(candidate.1.values())
        .map(|((name, value), other)| CounterDelta {
            name: name.clone(),
            baseline: *value,
            candidate: *other,
            delta: i128::from(*other) - i128::from(*value),
        })
        .collect();
    debug_assert_eq!(deltas.len(), baseline.1.len());
    debug_assert_eq!(baseline.1.len(), candidate.1.len());
    Ok(deltas)
}
