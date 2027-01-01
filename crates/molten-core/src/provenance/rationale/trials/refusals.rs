//! Refused evaluations: uncollected relations, unsupported rows and limits, exhausted budgets,
//! truncated output, and occurrence-exact identity.

use super::fixtures::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.project.reproducible_dependencies.explanation_outcomes]
#[test]
fn unavailable_and_incomplete_collections_refuse_instead_of_passing() {
    let snapshot = valid_input();
    assert!(validate_release_dependencies(&snapshot).is_valid());
    let cases = [
        (
            CollectionDeclaration {
                archive_observations: CollectionState::Incomplete,
                ..CollectionDeclaration::COMPLETED
            },
            FactRelation::ArchiveObservation,
            false,
        ),
        (
            CollectionDeclaration {
                dependency_observations: CollectionState::Unavailable,
                ..CollectionDeclaration::COMPLETED
            },
            FactRelation::DependencyObservation,
            true,
        ),
        (
            CollectionDeclaration {
                registry_observations: CollectionState::Incomplete,
                ..CollectionDeclaration::COMPLETED
            },
            FactRelation::RegistryObservation,
            false,
        ),
    ];
    for (collections, relation, unavailable) in cases {
        let outcome = explain_release_dependencies(&ExplanationRequest {
            collections,
            ..request(&snapshot)
        });
        assert!(!outcome.admits_release(), "{relation:?}");
        assert!(outcome.report().is_none(), "{relation:?}");
        let is_refused = if unavailable {
            matches!(&outcome, ExplanationOutcome::Unavailable { relation: actual, .. } if *actual == relation)
        } else {
            matches!(&outcome, ExplanationOutcome::Incomplete { relation: actual, .. } if *actual == relation)
        };
        assert!(is_refused, "{outcome:?}");
    }
    assert!(completed(&snapshot).validator_admits);
}

#[test]
fn absence_support_requires_a_completed_relation() {
    let snapshot = absent_archive_observation();
    let report = completed(&snapshot);
    let mut binding = report.binding.clone();
    binding.collections.archive_observations = CollectionState::Incomplete;
    assert_eq!(
        verify_explanation_references(&snapshot, &binding, &report.explanations),
        Err(ReferenceIssue::AbsenceNotCompleted {
            relation: FactRelation::ArchiveObservation,
        })
    );

    let mut present = snapshot.clone();
    present.archive_observations.push(valid_input().archive_observations[0].clone());
    let mut rebound = report.binding.clone();
    rebound.snapshot_ref = completed(&present).binding.snapshot_ref;
    assert_eq!(
        verify_explanation_references(&present, &rebound, &report.explanations),
        Err(ReferenceIssue::AbsenceContradicted {
            relation: FactRelation::ArchiveObservation,
            key: OCTET_ARCHIVE.to_owned(),
        })
    );
}

// r[verify molten.project.reproducible_dependencies.explanation_outcomes]
#[test]
fn unsupported_rows_and_limits_refuse() {
    let mut oversized = valid_input();
    let extra = oversized.observations[0].clone();
    oversized.observations.resize(MAX_DEPENDENCY_ROWS + 1, extra);
    let outcome = explain_release_dependencies(&request(&oversized));
    assert!(matches!(
        outcome,
        ExplanationOutcome::Unsupported {
            reason: UnsupportedInput::RowBound {
                relation: FactRelation::DependencyObservation,
                observed,
                maximum: MAX_DEPENDENCY_ROWS,
            },
            ..
        } if observed == MAX_DEPENDENCY_ROWS + 1
    ));
    assert!(!outcome.admits_release());
    assert!(has_code(&oversized, DiagnosticCode::BoundExceeded, "dependency observations"));

    let snapshot = valid_input();
    for limits in [
        ExplanationLimits {
            max_steps: 0,
            ..ExplanationLimits::MAXIMUM
        },
        ExplanationLimits {
            max_steps: MAX_EXPLANATION_STEPS + 1,
            ..ExplanationLimits::MAXIMUM
        },
        ExplanationLimits {
            max_depth: MAX_EXPLANATION_DEPTH + 1,
            ..ExplanationLimits::MAXIMUM
        },
        ExplanationLimits {
            max_output_bytes: MAX_EXPLANATION_OUTPUT_BYTES + 1,
            ..ExplanationLimits::MAXIMUM
        },
    ] {
        let outcome = with_limits(&snapshot, limits);
        assert!(
            matches!(outcome, ExplanationOutcome::Unsupported {
                reason: UnsupportedInput::Limits,
                ..
            }),
            "{limits:?}"
        );
        assert!(!outcome.admits_release());
    }
}

// r[verify molten.project.reproducible_dependencies.explanation_outcomes]
#[test]
fn budget_exhaustion_refuses_without_a_pass() {
    let valid = valid_input();
    let facts = with_limits(&valid, ExplanationLimits {
        max_facts: 7,
        ..ExplanationLimits::MAXIMUM
    });
    assert!(matches!(facts, ExplanationOutcome::BudgetExhausted {
        budget: ExplanationBudget::Facts,
        maximum: 7,
        ..
    }));
    assert!(!facts.admits_release());

    let steps = with_limits(&valid, ExplanationLimits {
        max_steps: 3,
        ..ExplanationLimits::MAXIMUM
    });
    assert!(matches!(steps, ExplanationOutcome::BudgetExhausted {
        budget: ExplanationBudget::Steps,
        maximum: 3,
        ..
    }));
    assert!(!steps.admits_release());

    let shallow = ExplanationLimits {
        max_depth: 1,
        ..ExplanationLimits::MAXIMUM
    };
    let depth = with_limits(&absent_archive_observation(), shallow);
    assert!(matches!(depth, ExplanationOutcome::BudgetExhausted {
        budget: ExplanationBudget::Depth,
        maximum: 1,
        ..
    }));
    assert!(matches!(with_limits(&lock_source_drift(), shallow), ExplanationOutcome::Completed(_)));
    assert!(matches!(with_limits(&valid, shallow), ExplanationOutcome::Completed(report) if report.validator_admits));
}

// r[verify molten.project.reproducible_dependencies.explanation_outcomes]
#[test]
fn output_bound_truncates_explicitly() {
    let snapshot = crossed_packages();
    let full = completed(&snapshot);
    assert_eq!(full.explanations.len(), 4);
    let first = full.explanations[0].render().len();
    let limits = ExplanationLimits {
        max_output_bytes: first,
        ..ExplanationLimits::MAXIMUM
    };
    let ExplanationOutcome::Truncated(report) = with_limits(&snapshot, limits) else {
        panic!("a bound below the full output must truncate explicitly");
    };
    assert_eq!(report.explanations, full.explanations[..1]);
    assert_eq!(report.omitted_explanations, 3);
    assert_eq!(report.usage.output_bytes, first);
    assert!(!report.validator_admits);
    verify_explanation_references(&snapshot, &report.binding, &report.explanations).expect("shown explanations");
    assert_eq!(
        verify_explanation_references(&snapshot, &report.binding, &full.explanations),
        Err(ReferenceIssue::LimitsExceeded {
            rule: full.explanations[1].rule,
        })
    );

    let valid = valid_input();
    let quiet = with_limits(&valid, ExplanationLimits {
        max_output_bytes: 1,
        ..ExplanationLimits::MAXIMUM
    });
    assert!(matches!(&quiet, ExplanationOutcome::Completed(report) if report.explanations.is_empty()));
    assert!(quiet.admits_release());
}

#[test]
fn snapshot_identity_binds_occurrence_order_and_multiplicity() {
    let base = valid_input();
    let base_report = completed(&base);

    let mut reordered = base.clone();
    reordered.observations.reverse();
    let reordered_report = completed(&reordered);
    assert_ne!(reordered_report.binding.snapshot_ref, base_report.binding.snapshot_ref);
    assert_eq!(
        validate_release_dependencies(&reordered).canonical_material,
        validate_release_dependencies(&base).canonical_material
    );

    let mut repeated = base.clone();
    repeated.observations.push(base.observations[BASALT_OBSERVATION].clone());
    assert_ne!(completed(&repeated).binding.snapshot_ref, base_report.binding.snapshot_ref);

    let mut limited = base_report.binding.clone();
    limited.limits.max_steps -= 1;
    assert_ne!(limited.binding_ref(), base_report.binding.binding_ref());
    assert_eq!(completed(&base).binding.binding_ref(), base_report.binding.binding_ref());
}
