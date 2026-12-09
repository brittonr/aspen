//! Explanations follow the validator's rows and stay grounded in their exact snapshot.

use super::fixtures::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.project.reproducible_dependencies.explanation_outcomes]
// r[verify molten.project.reproducible_dependencies.explanation_references]
#[test]
fn corpus_explanations_follow_validator_rows_and_ground_in_their_snapshot() {
    for case in corpus() {
        let report = completed(&case.snapshot);
        let mut explained: Vec<_> = report.explanations.iter().map(|row| (row.rule, row.subject.as_str())).collect();
        explained.sort();
        let mut expected = case.expected.clone();
        expected.sort();
        assert_eq!(explained, expected, "{}", case.name);
        assert_eq!(report.validator_admits, validate_release_dependencies(&case.snapshot).is_valid(), "{}", case.name);
        assert_eq!(report.omitted_explanations, 0, "{}", case.name);
        verify_explanation_references(&case.snapshot, &report.binding, &report.explanations)
            .unwrap_or_else(|issue| panic!("{}: {issue:?}", case.name));
    }
}

#[test]
fn missing_observation_present_missing_field_and_archive_absence_stay_distinct() {
    let absent = absent_dependency_observation();
    assert!(has_code(&absent, DiagnosticCode::MissingSourceRow, BASALT));
    assert!(!has_code(&absent, DiagnosticCode::LockDrift, BASALT));
    assert!(completed(&absent).explanations.is_empty());

    let mut missing_field = valid_input();
    missing_field.observations[VALENCE_OBSERVATION].lock_revision = None;
    let report = completed(&missing_field);
    let drift = explanation(&report, ExplanationRule::GitLockRevision, VALENCE);
    let observed = &drift.support[1];
    assert!(
        matches!(observed, SupportRef::Field { value: None, occurrence, .. } if *occurrence == VALENCE_OBSERVATION)
    );
    assert!(!has_code(&missing_field, DiagnosticCode::MissingSourceRow, VALENCE));

    let absent_archive = completed(&absent_archive_observation());
    let absence = explanation(&absent_archive, ExplanationRule::ArchiveObservationAbsent, OCTET_ARCHIVE);
    assert!(matches!(&absence.support[1], SupportRef::Absent {
        relation: FactRelation::ArchiveObservation,
        ..
    }));
    assert_eq!(absence.code(), DiagnosticCode::MissingArchiveReceipt);
    assert_eq!(absence.rule.depth(), MAX_EXPLANATION_DEPTH);
}

#[test]
fn duplicate_observations_reference_the_occurrence_the_validator_reads() {
    let snapshot = duplicate_observation_last_drifted();
    let report = completed(&snapshot);
    let drift = explanation(&report, ExplanationRule::GitLockRevision, BASALT);
    let last = snapshot.observations.len() - 1;
    assert!(matches!(&drift.support[1], SupportRef::Field { occurrence, .. } if *occurrence == last));
    assert!(has_code(&snapshot, DiagnosticCode::DuplicateDependency, BASALT));

    let mut forged = drift;
    forged.support[1] = SupportRef::Field {
        relation: FactRelation::DependencyObservation,
        occurrence: BASALT_OBSERVATION,
        field: ExplainedField::LockRevision,
        value: snapshot.observations[BASALT_OBSERVATION].lock_revision.clone(),
    };
    assert_eq!(
        verify_explanation_references(&snapshot, &report.binding, &[forged]),
        Err(ReferenceIssue::NonEffectiveOccurrence {
            relation: FactRelation::DependencyObservation,
            occurrence: BASALT_OBSERVATION,
        })
    );
}

#[test]
fn facts_of_two_packages_are_never_joined() {
    let snapshot = crossed_packages();
    let report = completed(&snapshot);
    for row in &report.explanations {
        let SupportRef::Field { occurrence, .. } = &row.support[1] else {
            panic!("drift support must reference an observation field");
        };
        assert_eq!(snapshot.observations[*occurrence].manifest_dependency, row.subject);
    }

    // The valence row now carries exactly basalt's expected lock source: a value join would match
    // it.
    let mut forged = explanation(&report, ExplanationRule::GitLockSourceCoordinate, BASALT);
    forged.support[1] = SupportRef::Field {
        relation: FactRelation::DependencyObservation,
        occurrence: VALENCE_OBSERVATION,
        field: ExplainedField::LockSourceCoordinate,
        value: snapshot.observations[VALENCE_OBSERVATION].lock_source_coordinate.clone(),
    };
    assert_eq!(
        verify_explanation_references(&snapshot, &report.binding, &[forged]),
        Err(ReferenceIssue::CrossSubject {
            relation: FactRelation::DependencyObservation,
            occurrence: VALENCE_OBSERVATION,
        })
    );
}

#[test]
fn support_that_does_not_satisfy_the_rule_is_rejected() {
    let snapshot = valid_input();
    let report = completed(&snapshot);
    let revision = snapshot.dependencies[0].immutable_revision.clone();
    let fabricated = Explanation {
        rule: ExplanationRule::GitLockRevision,
        subject: BASALT.to_owned(),
        support: vec![
            SupportRef::Field {
                relation: FactRelation::DependencyExpectation,
                occurrence: 0,
                field: ExplainedField::ImmutableRevision,
                value: Some(revision.clone()),
            },
            SupportRef::Field {
                relation: FactRelation::DependencyObservation,
                occurrence: BASALT_OBSERVATION,
                field: ExplainedField::LockRevision,
                value: Some(revision),
            },
        ],
    };
    assert_eq!(
        verify_explanation_references(&snapshot, &report.binding, &[fabricated]),
        Err(ReferenceIssue::NotDerived {
            rule: ExplanationRule::GitLockRevision,
        })
    );
}

// r[verify molten.project.reproducible_dependencies.explanation_outcomes]
#[test]
fn replacing_a_snapshot_cannot_retain_stale_conclusions() {
    let drifted = lock_source_drift();
    let stale = completed(&drifted);
    assert_eq!(stale.explanations.len(), 1);

    let corrected = valid_input();
    let fresh = completed(&corrected);
    assert!(fresh.explanations.is_empty());
    assert_ne!(fresh.binding.snapshot_ref, stale.binding.snapshot_ref);
    assert!(matches!(
        verify_explanation_references(&corrected, &stale.binding, &stale.explanations),
        Err(ReferenceIssue::StaleSnapshot { .. })
    ));
    assert_eq!(
        verify_explanation_references(&corrected, &fresh.binding, &stale.explanations),
        Err(ReferenceIssue::ValueMismatch {
            relation: FactRelation::DependencyObservation,
            occurrence: BASALT_OBSERVATION,
            field: ExplainedField::LockSourceCoordinate,
        })
    );

    let mut removed = drifted;
    removed.observations.remove(BASALT_OBSERVATION);
    let after_removal = completed(&removed);
    assert!(after_removal.explanations.is_empty());
    assert!(has_code(&removed, DiagnosticCode::MissingSourceRow, BASALT));
    assert_eq!(
        verify_explanation_references(&removed, &after_removal.binding, &stale.explanations),
        Err(ReferenceIssue::MissingOccurrence {
            relation: FactRelation::DependencyObservation,
            occurrence: BASALT_OBSERVATION,
        })
    );
}

/// Pins the framed identity bytes: lengths are big-endian `u64`, so the snapshot and binding refs
/// of the shared valid fixture never move with the Rust integer conversion that frames them.
#[test]
fn snapshot_and_binding_identities_are_pinned() {
    let report = completed(&valid_input());
    assert_eq!(
        report.binding.snapshot_ref,
        "blake3:b9cde0d976283b0daa13e84ffa1e35a93cf0620661c7dbfee325fc710c3f70db"
    );
    assert_eq!(
        report.binding.binding_ref(),
        "blake3:87ef33bb9dbf34b8976717f804626e021d5223c98075e9098256d05564582a51"
    );
}
