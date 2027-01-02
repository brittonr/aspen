//! One fresh, bounded evaluation: limit, row-bound, collection, and budget gates around derivation.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.project.reproducible_dependencies.explanation_outcomes]
// r[impl molten.project.reproducible_dependencies.explanation_references]
/// Explain the selected diagnostic families of one snapshot, fresh and bounded.
pub fn explain_release_dependencies(request: &ExplanationRequest<'_>) -> ExplanationOutcome {
    let snapshot = request.snapshot;
    let snapshot_ref = fingerprint::snapshot_identity(snapshot);
    if !request.limits.is_supported() {
        return ExplanationOutcome::Unsupported {
            snapshot_ref,
            reason: UnsupportedInput::Limits,
        };
    }
    if let Some(reason) = unsupported_row_bound(snapshot) {
        return ExplanationOutcome::Unsupported { snapshot_ref, reason };
    }
    if let Some(outcome) = uncompleted_collection(&snapshot_ref, request.collections) {
        return outcome;
    }
    let facts = projected_fact_count(snapshot);
    if facts > request.limits.max_facts {
        return budget_exhausted(snapshot_ref, ExplanationBudget::Facts, request.limits.max_facts);
    }
    let mut meter = scan::StepMeter {
        used: 0,
        max_steps: request.limits.max_steps,
    };
    let Ok(mut explanations) = scan::derive_explanations(snapshot, &mut meter) else {
        return budget_exhausted(snapshot_ref, ExplanationBudget::Steps, request.limits.max_steps);
    };
    let depth = explanations.iter().map(|explanation| explanation.rule.depth()).max().unwrap_or(0);
    if depth > request.limits.max_depth {
        return budget_exhausted(snapshot_ref, ExplanationBudget::Depth, usize::from(request.limits.max_depth));
    }
    explanations.sort();
    let derived = explanations.len();
    let (explanations, output_bytes) = bound_output(explanations, request.limits.max_output_bytes);
    let report = ExplanationReport {
        binding: ExplanationBinding {
            snapshot_ref,
            rule_revision: EXPLANATION_RULE_REVISION.to_owned(),
            collections: request.collections,
            limits: request.limits,
        },
        validator_admits: validate_release_dependencies(snapshot).is_valid(),
        omitted_explanations: derived.saturating_sub(explanations.len()),
        explanations,
        usage: ExplanationUsage {
            facts,
            steps: meter.used,
            depth,
            output_bytes,
        },
    };
    debug_assert!(report.usage.output_bytes <= request.limits.max_output_bytes);
    debug_assert_eq!(report.explanations.len().saturating_add(report.omitted_explanations), derived);
    if report.omitted_explanations == 0 {
        ExplanationOutcome::Completed(report)
    } else {
        ExplanationOutcome::Truncated(report)
    }
}

const fn budget_exhausted(snapshot_ref: String, budget: ExplanationBudget, maximum: usize) -> ExplanationOutcome {
    ExplanationOutcome::BudgetExhausted {
        snapshot_ref,
        budget,
        maximum,
    }
}

fn unsupported_row_bound(snapshot: &ReleaseDependencyInput) -> Option<UnsupportedInput> {
    [
        (FactRelation::DependencyExpectation, snapshot.dependencies.len(), MAX_DEPENDENCY_ROWS),
        (FactRelation::DependencyObservation, snapshot.observations.len(), MAX_DEPENDENCY_ROWS),
        (FactRelation::RegistryExpectation, snapshot.registry_dependencies.len(), MAX_REGISTRY_ROWS),
        (FactRelation::RegistryObservation, snapshot.registry_observations.len(), MAX_REGISTRY_ROWS),
        (FactRelation::ArchiveExpectation, snapshot.archive_receipts.len(), MAX_ARCHIVE_RECEIPTS),
        (FactRelation::ArchiveObservation, snapshot.archive_observations.len(), MAX_ARCHIVE_RECEIPTS),
    ]
    .into_iter()
    .find(|(_, observed, maximum)| observed > maximum)
    .map(|(relation, observed, maximum)| UnsupportedInput::RowBound {
        relation,
        observed,
        maximum,
    })
}

fn uncompleted_collection(snapshot_ref: &str, collections: CollectionDeclaration) -> Option<ExplanationOutcome> {
    collections.states().into_iter().find_map(|(relation, state)| match state {
        CollectionState::Completed => None,
        CollectionState::Incomplete => Some(ExplanationOutcome::Incomplete {
            snapshot_ref: snapshot_ref.to_owned(),
            relation,
        }),
        CollectionState::Unavailable => Some(ExplanationOutcome::Unavailable {
            snapshot_ref: snapshot_ref.to_owned(),
            relation,
        }),
    })
}

fn projected_fact_count(snapshot: &ReleaseDependencyInput) -> usize {
    snapshot
        .dependencies
        .len()
        .saturating_add(snapshot.observations.len())
        .saturating_add(snapshot.registry_dependencies.len())
        .saturating_add(snapshot.registry_observations.len())
        .saturating_add(snapshot.archive_receipts.len())
        .saturating_add(snapshot.archive_observations.len())
}

fn bound_output(explanations: Vec<Explanation>, max_output_bytes: usize) -> (Vec<Explanation>, usize) {
    let mut output_bytes = 0_usize;
    let mut shown = Vec::with_capacity(explanations.len());
    for explanation in explanations {
        let Some(next) = output_bytes.checked_add(explanation.render().len()) else {
            break;
        };
        if next > max_output_bytes {
            break;
        }
        output_bytes = next;
        shown.push(explanation);
    }
    (shown, output_bytes)
}
