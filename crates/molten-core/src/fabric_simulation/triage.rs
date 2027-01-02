use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const SHRINK_ATTEMPT_INCREMENT: u64 = 1;
const SHRINK_REMOVAL_INCREMENT: u64 = 1;
const SHRINK_DIVISOR: u64 = 2;
const FINGERPRINT_DOMAIN: &str = "molten.fabric-simulation.failure-fingerprint.v2";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShrinkIssue {
    OriginalFailureNotReproduced,
    AttemptBoundExceeded { attempts: u64, maximum: u64 },
    InvalidOriginalWorld(Vec<WorldIssue>),
    Overflow(&'static str),
}

// r[impl molten.fabric_simulation.causal_exploration]
pub fn compare_replay(expected: &[SchedulerChoiceRecord], actual: &[SchedulerChoiceRecord]) -> ReplayComparison {
    let shared = expected.len().min(actual.len());
    for index in 0..shared {
        let expected_record = &expected[index];
        let actual_record = &actual[index];
        if let Some(divergence) = record_divergence(expected_record, actual_record) {
            return ReplayComparison {
                matches: false,
                first_divergence: Some(divergence),
            };
        }
    }
    if expected.len() != actual.len() {
        let (position, expected_choice_id, eligible_choice_ids) = if expected.len() > shared {
            let record = &expected[shared];
            (record.position, record.selected.choice_id.clone(), Vec::new())
        } else {
            let record = &actual[shared];
            (record.position, "end-of-trace".to_string(), choice_ids(&record.eligible))
        };
        return ReplayComparison {
            matches: false,
            first_divergence: Some(ReplayDivergence {
                position,
                expected_choice_id,
                eligible_choice_ids,
                diagnostic: "scheduler trace length diverged".to_string(),
            }),
        };
    }
    debug_assert_eq!(expected.len(), actual.len());
    debug_assert_eq!(shared, expected.len());
    ReplayComparison {
        matches: true,
        first_divergence: None,
    }
}

// r[impl molten.fabric_simulation.collision_free_workload_and_complete_comparison]
fn record_divergence(expected: &SchedulerChoiceRecord, actual: &SchedulerChoiceRecord) -> Option<ReplayDivergence> {
    mismatched_field(expected, actual).map(|field| ReplayDivergence {
        position: expected.position.min(actual.position),
        expected_choice_id: expected.selected.choice_id.clone(),
        eligible_choice_ids: choice_ids(&actual.eligible),
        diagnostic: format!("scheduler record diverged at {field}"),
    })
}

/// The first record field that differs, checked in the canonical comparison order.
fn mismatched_field(expected: &SchedulerChoiceRecord, actual: &SchedulerChoiceRecord) -> Option<&'static str> {
    if expected.position != actual.position {
        return Some("position");
    }
    if expected.virtual_tick != actual.virtual_tick {
        return Some("virtual-tick");
    }
    if expected.selected.generation != actual.selected.generation {
        return Some("generation");
    }
    if expected.selected.choice_id != actual.selected.choice_id {
        return Some("choice-id");
    }
    if expected.selected.kind != actual.selected.kind {
        return Some("choice-kind");
    }
    if expected.selected.node_id != actual.selected.node_id {
        return Some("node-id");
    }
    if expected.selected.ready_at_tick != actual.selected.ready_at_tick {
        return Some("ready-at-tick");
    }
    if expected.semantic_output_ref != actual.semantic_output_ref {
        return Some("semantic-output-ref");
    }
    if !expected
        .eligible
        .iter()
        .map(|choice| &choice.choice_id)
        .eq(actual.eligible.iter().map(|choice| &choice.choice_id))
    {
        return Some("eligible-set");
    }
    if expected.eligible != actual.eligible {
        return Some("eligible-metadata");
    }
    debug_assert_eq!(expected.position, actual.position);
    debug_assert_eq!(expected.eligible, actual.eligible);
    None
}

// r[impl molten.fabric_simulation.causal_exploration]
pub fn failure_fingerprint(summary: &SimulationRunSummary) -> Option<FailureFingerprint> {
    if summary.decision == SimulationDecision::Pass {
        return None;
    }
    let mut failed_invariants = summary
        .invariant_results
        .iter()
        .filter(|result| !result.passed)
        .map(|result| invariant_fingerprint_key(&result.invariant))
        .collect::<Vec<_>>();
    failed_invariants.sort();
    failed_invariants.dedup();
    let first_failure_sequence = summary
        .invariant_results
        .iter()
        .filter(|result| !result.passed)
        .filter_map(|result| result.first_failure_sequence)
        .min();
    // r[impl molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let mut framed = super::framing::FramedDigest::new(FINGERPRINT_DOMAIN);
    framed.text(summary.decision.as_str());
    framed.count(failed_invariants.len());
    for invariant in &failed_invariants {
        framed.text(invariant);
    }
    framed.optional_number(first_failure_sequence);
    let fingerprint_ref = framed.content_ref();
    debug_assert_ne!(summary.decision, SimulationDecision::Pass);
    debug_assert!(!fingerprint_ref.is_empty());
    Some(FailureFingerprint {
        decision: summary.decision,
        failed_invariants,
        first_failure_sequence,
        fingerprint_ref,
    })
}

fn invariant_fingerprint_key(invariant: &SimulationInvariant) -> String {
    match invariant {
        SimulationInvariant::Universal(kind) => format!("universal:{}", kind.as_str()),
        SimulationInvariant::ExtensionSemantic { service, invariant_id } => {
            format!("extension:{}:{}", service.as_str(), invariant_id)
        }
    }
}

// r[impl molten.fabric_simulation.causal_exploration]
pub fn shrink_simulation_failure(
    original: &SimulatedWorldManifest,
    mut rerun_candidate: impl FnMut(&AdmittedSimulatedWorld) -> Option<FailureFingerprint>,
) -> Result<ShrinkResult, ShrinkIssue> {
    let admitted = admit_simulated_world(original).map_err(ShrinkIssue::InvalidOriginalWorld)?;
    let original_fingerprint = rerun_candidate(&admitted).ok_or(ShrinkIssue::OriginalFailureNotReproduced)?;
    let maximum = original.bounds.max_shrink_attempts.min(MAX_SHRINK_ATTEMPTS);
    let mut current = original.clone();
    let mut attempts = 0_u64;
    let mut removed_workload_steps = 0_u64;
    loop {
        let mut has_changed = false;
        if current.workload.len() > 1 {
            let mut candidate = current.clone();
            candidate.workload.pop();
            if try_candidate(&candidate, &original_fingerprint, &mut rerun_candidate, &mut attempts, maximum)? {
                current = candidate;
                removed_workload_steps = removed_workload_steps
                    .checked_add(SHRINK_REMOVAL_INCREMENT)
                    .ok_or(ShrinkIssue::Overflow("removed-workload-steps"))?;
                has_changed = true;
            }
        }
        if !current.faults.is_empty() {
            let mut candidate = current.clone();
            candidate.faults.pop();
            if try_candidate(&candidate, &original_fingerprint, &mut rerun_candidate, &mut attempts, maximum)? {
                current = candidate;
                has_changed = true;
            }
        }
        if current.nodes.len() > 1 {
            let candidate_node = current.nodes.last().map(|node| node.node_id.clone());
            if let Some(candidate_node) = candidate_node
                && node_is_removable(&current, &candidate_node)
            {
                let mut candidate = current.clone();
                candidate.nodes.retain(|node| node.node_id != candidate_node);
                if try_candidate(&candidate, &original_fingerprint, &mut rerun_candidate, &mut attempts, maximum)? {
                    current = candidate;
                    has_changed = true;
                }
            }
        }
        let mut candidate = current.clone();
        let reduced_resources = reduce_positive_bound(candidate.bounds.max_resource_units);
        let reduced_trace = reduce_positive_bound(candidate.bounds.max_trace_bytes);
        if reduced_resources < candidate.bounds.max_resource_units || reduced_trace < candidate.bounds.max_trace_bytes {
            candidate.bounds.max_resource_units = reduced_resources;
            candidate.bounds.max_trace_bytes = reduced_trace;
            if try_candidate(&candidate, &original_fingerprint, &mut rerun_candidate, &mut attempts, maximum)? {
                current = candidate;
                has_changed = true;
            }
        }
        if !has_changed {
            break;
        }
    }
    let admitted = admit_simulated_world(&current).map_err(ShrinkIssue::InvalidOriginalWorld)?;
    let is_failure_preserved = rerun_candidate(&admitted) == Some(original_fingerprint);
    debug_assert!(attempts <= maximum);
    debug_assert!(current.workload.len() <= original.workload.len());
    Ok(ShrinkResult {
        world: current,
        attempts,
        removed_workload_steps,
        failure_preserved: is_failure_preserved,
    })
}

fn try_candidate(
    candidate: &SimulatedWorldManifest,
    original_fingerprint: &FailureFingerprint,
    mut rerun_candidate: impl FnMut(&AdmittedSimulatedWorld) -> Option<FailureFingerprint>,
    attempts: &mut u64,
    maximum: u64,
) -> Result<bool, ShrinkIssue> {
    *attempts = attempts.checked_add(SHRINK_ATTEMPT_INCREMENT).ok_or(ShrinkIssue::Overflow("shrink-attempts"))?;
    if *attempts > maximum {
        return Err(ShrinkIssue::AttemptBoundExceeded {
            attempts: *attempts,
            maximum,
        });
    }
    let Ok(admitted) = admit_simulated_world(candidate) else {
        return Ok(false);
    };
    Ok(rerun_candidate(&admitted) == Some(original_fingerprint.clone()))
}

fn node_is_removable(world: &SimulatedWorldManifest, node_id: &str) -> bool {
    !world.workload.iter().any(|step| step.node_id == node_id)
        && !world.faults.iter().any(|fault| fault.target == node_id)
}

fn reduce_positive_bound(value: u64) -> u64 {
    (value / SHRINK_DIVISOR).max(1)
}

fn choice_ids(choices: &[EligibleChoice]) -> Vec<String> {
    choices.iter().map(|choice| choice.choice_id.clone()).collect()
}
