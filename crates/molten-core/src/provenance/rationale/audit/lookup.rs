//! Field resolution and effective-occurrence lookup over immutable release snapshots.

use super::*;

const TRUE_VALUE: &str = "true";

/// One referenced field: the row's join key and the value (`None` for a present row with a missing
/// field).
pub(super) struct ResolvedField<'a> {
    pub(super) key: &'a str,
    pub(super) value: Option<&'a str>,
}

struct FieldTarget {
    rule: ExplanationRule,
    relation: FactRelation,
    occurrence: usize,
    field: ExplainedField,
}

pub(super) fn resolve_field(
    snapshot: &ReleaseDependencyInput,
    rule: ExplanationRule,
    relation: FactRelation,
    occurrence: usize,
    field: ExplainedField,
) -> Result<ResolvedField<'_>, ReferenceIssue> {
    let missing = ReferenceIssue::MissingOccurrence { relation, occurrence };
    let shape = ReferenceIssue::SupportShape { rule };
    let (key, value) = match relation {
        FactRelation::DependencyExpectation => {
            let row = snapshot.dependencies.get(occurrence).ok_or(missing)?;
            let value = match field {
                ExplainedField::SourceCoordinate => &row.source_coordinate,
                ExplainedField::ImmutableRevision => &row.immutable_revision,
                _ => return Err(shape),
            };
            (&row.manifest_dependency, Some(value.as_str()))
        }
        FactRelation::DependencyObservation => {
            let row = snapshot.observations.get(occurrence).ok_or(missing)?;
            let value = match field {
                ExplainedField::LockSourceCoordinate => &row.lock_source_coordinate,
                ExplainedField::LockRevision => &row.lock_revision,
                _ => return Err(shape),
            };
            (&row.manifest_dependency, value.as_deref())
        }
        FactRelation::RegistryExpectation => {
            let row = snapshot.registry_dependencies.get(occurrence).ok_or(missing)?;
            let value = match field {
                ExplainedField::PackageVersion => &row.package_version,
                ExplainedField::SourceCoordinate => &row.source_coordinate,
                ExplainedField::Checksum => &row.checksum,
                _ => return Err(shape),
            };
            (&row.manifest_dependency, Some(value.as_str()))
        }
        FactRelation::RegistryObservation => {
            let row = snapshot.registry_observations.get(occurrence).ok_or(missing)?;
            let value = match field {
                ExplainedField::LockPackageVersion => &row.lock_package_version,
                ExplainedField::LockSourceCoordinate => &row.lock_source_coordinate,
                ExplainedField::LockChecksum => &row.lock_checksum,
                _ => return Err(shape),
            };
            (&row.manifest_dependency, value.as_deref())
        }
        FactRelation::ArchiveExpectation | FactRelation::ArchiveObservation => {
            return resolve_archive_field(snapshot, FieldTarget {
                rule,
                relation,
                occurrence,
                field,
            });
        }
    };
    debug_assert!(!matches!(relation, FactRelation::ArchiveExpectation | FactRelation::ArchiveObservation));
    debug_assert!(
        value.is_some() || matches!(relation, FactRelation::DependencyObservation | FactRelation::RegistryObservation)
    );
    Ok(ResolvedField { key, value })
}

fn resolve_archive_field(
    snapshot: &ReleaseDependencyInput,
    target: FieldTarget,
) -> Result<ResolvedField<'_>, ReferenceIssue> {
    let missing = ReferenceIssue::MissingOccurrence {
        relation: target.relation,
        occurrence: target.occurrence,
    };
    let shape = ReferenceIssue::SupportShape { rule: target.rule };
    let resolved = match target.relation {
        FactRelation::ArchiveExpectation => {
            let row = snapshot.archive_receipts.get(target.occurrence).ok_or(missing)?;
            if target.field != ExplainedField::ArchivePath {
                return Err(shape);
            }
            ResolvedField {
                key: &row.id,
                value: Some(row.archive_path.as_str()),
            }
        }
        FactRelation::ArchiveObservation => {
            let row = snapshot.archive_observations.get(target.occurrence).ok_or(missing)?;
            if target.field != ExplainedField::ArchivePresent {
                return Err(shape);
            }
            ResolvedField {
                key: &row.id,
                value: Some(if row.archive_present {
                    TRUE_VALUE
                } else {
                    REPORTED_ABSENT_VALUE
                }),
            }
        }
        FactRelation::DependencyExpectation
        | FactRelation::DependencyObservation
        | FactRelation::RegistryExpectation
        | FactRelation::RegistryObservation => return Err(shape),
    };
    debug_assert!(matches!(target.relation, FactRelation::ArchiveExpectation | FactRelation::ArchiveObservation));
    debug_assert!(resolved.value.is_some());
    Ok(resolved)
}

/// For observation relations, the occurrence the validator reads for `key`: the last row with that
/// key.
pub(super) fn effective_occurrence(
    snapshot: &ReleaseDependencyInput,
    relation: FactRelation,
    key: &str,
) -> Option<usize> {
    match relation {
        FactRelation::DependencyObservation => {
            snapshot.observations.iter().rposition(|row| row.manifest_dependency == key)
        }
        FactRelation::RegistryObservation => {
            snapshot.registry_observations.iter().rposition(|row| row.manifest_dependency == key)
        }
        FactRelation::ArchiveObservation => snapshot.archive_observations.iter().rposition(|row| row.id == key),
        FactRelation::DependencyExpectation | FactRelation::RegistryExpectation | FactRelation::ArchiveExpectation => {
            None
        }
    }
}
