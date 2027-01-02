//! Step-metered derivation of drift and archive-absence explanations from snapshot occurrences.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) struct StepMeter {
    pub(super) used: usize,
    pub(super) max_steps: usize,
}

pub(super) struct StepsExhausted;

impl StepMeter {
    fn charge(&mut self) -> Result<(), StepsExhausted> {
        if self.used >= self.max_steps {
            return Err(StepsExhausted);
        }
        self.used = self.used.saturating_add(1);
        Ok(())
    }
}

pub(super) fn derive_explanations(
    snapshot: &ReleaseDependencyInput,
    meter: &mut StepMeter,
) -> Result<Vec<Explanation>, StepsExhausted> {
    let mut explanations = Vec::new();
    derive_git_lock_drift(snapshot, meter, &mut explanations)?;
    derive_registry_lock_drift(snapshot, meter, &mut explanations)?;
    derive_archive_absence(snapshot, meter, &mut explanations)?;
    Ok(explanations)
}

/// Index rows by key; the last occurrence wins, exactly as the validator's observation index.
fn effective_occurrences<'a, T>(
    rows: &'a [T],
    key: impl Fn(&'a T) -> &'a str,
    meter: &mut StepMeter,
) -> Result<alloc::collections::BTreeMap<&'a str, usize>, StepsExhausted> {
    let mut index = alloc::collections::BTreeMap::new();
    for (occurrence, row) in rows.iter().enumerate() {
        meter.charge()?;
        // One entry per row at most: the index never outgrows the rows it indexes.
        if index.len() >= rows.len() {
            break;
        }
        index.insert(key(row), occurrence);
    }
    Ok(index)
}

#[derive(Clone, Copy)]
struct OccurrencePair<'a> {
    subject: &'a str,
    expected: usize,
    observed: usize,
}

/// One drift rule applied to one expectation/observation occurrence pair and its two values.
#[derive(Clone, Copy)]
struct DriftCheck<'a> {
    drift: grammar::DriftRule,
    pair: OccurrencePair<'a>,
    expected: &'a str,
    observed: Option<&'a str>,
}

fn derive_git_lock_drift(
    snapshot: &ReleaseDependencyInput,
    meter: &mut StepMeter,
    explanations: &mut impl VecSink<Explanation>,
) -> Result<(), StepsExhausted> {
    let observations = effective_occurrences(&snapshot.observations, |row| row.manifest_dependency.as_str(), meter)?;
    debug_assert!(observations.len() <= snapshot.observations.len());
    for (expected, expectation) in snapshot.dependencies.iter().enumerate() {
        meter.charge()?;
        // A missing observation is the validator's `MissingSourceRow`, never lock drift.
        let Some(&observed) = observations.get(expectation.manifest_dependency.as_str()) else {
            continue;
        };
        let observation = &snapshot.observations[observed];
        let pair = OccurrencePair {
            subject: &expectation.manifest_dependency,
            expected,
            observed,
        };
        let checks = [
            (grammar::GIT_LOCK_SOURCE, &expectation.source_coordinate, &observation.lock_source_coordinate),
            (grammar::GIT_LOCK_REVISION, &expectation.immutable_revision, &observation.lock_revision),
        ];
        for (drift, expected, observed) in checks {
            let check = DriftCheck {
                drift,
                pair,
                expected,
                observed: observed.as_deref(),
            };
            push_drift(check, meter, explanations)?;
        }
    }
    debug_assert!(meter.used <= meter.max_steps);
    Ok(())
}

fn derive_registry_lock_drift(
    snapshot: &ReleaseDependencyInput,
    meter: &mut StepMeter,
    explanations: &mut impl VecSink<Explanation>,
) -> Result<(), StepsExhausted> {
    let observations =
        effective_occurrences(&snapshot.registry_observations, |row| row.manifest_dependency.as_str(), meter)?;
    debug_assert!(observations.len() <= snapshot.registry_observations.len());
    for (expected, expectation) in snapshot.registry_dependencies.iter().enumerate() {
        meter.charge()?;
        let Some(&observed) = observations.get(expectation.manifest_dependency.as_str()) else {
            continue;
        };
        let observation = &snapshot.registry_observations[observed];
        let pair = OccurrencePair {
            subject: &expectation.manifest_dependency,
            expected,
            observed,
        };
        let checks = [
            (grammar::REGISTRY_LOCK_VERSION, &expectation.package_version, &observation.lock_package_version),
            (grammar::REGISTRY_LOCK_SOURCE, &expectation.source_coordinate, &observation.lock_source_coordinate),
            (grammar::REGISTRY_LOCK_CHECKSUM, &expectation.checksum, &observation.lock_checksum),
        ];
        for (drift, expected, observed) in checks {
            let check = DriftCheck {
                drift,
                pair,
                expected,
                observed: observed.as_deref(),
            };
            push_drift(check, meter, explanations)?;
        }
    }
    debug_assert!(meter.used <= meter.max_steps);
    Ok(())
}

fn push_drift(
    check: DriftCheck<'_>,
    meter: &mut StepMeter,
    explanations: &mut impl VecSink<Explanation>,
) -> Result<(), StepsExhausted> {
    let DriftCheck {
        drift,
        pair,
        expected,
        observed,
    } = check;
    meter.charge()?;
    if observed == Some(expected) {
        return Ok(());
    }
    meter.charge()?;
    debug_assert_ne!(observed, Some(expected));
    debug_assert!(meter.used <= meter.max_steps);
    explanations.push_item(Explanation {
        rule: drift.rule,
        subject: pair.subject.to_owned(),
        support: vec![
            SupportRef::Field {
                relation: drift.expected.0,
                occurrence: pair.expected,
                field: drift.expected.1,
                value: Some(expected.to_owned()),
            },
            SupportRef::Field {
                relation: drift.observed.0,
                occurrence: pair.observed,
                field: drift.observed.1,
                value: observed.map(str::to_owned),
            },
        ],
    });
    Ok(())
}

fn archive_absence_evidence(
    receipt: &ArchiveReceiptExpectation,
    observations: &alloc::collections::BTreeMap<&str, usize>,
    archive_observations: &[ArchiveReceiptObservation],
) -> Option<(ExplanationRule, SupportRef)> {
    match observations.get(receipt.id.as_str()) {
        None => Some((ExplanationRule::ArchiveObservationAbsent, SupportRef::Absent {
            relation: FactRelation::ArchiveObservation,
            key: receipt.id.clone(),
        })),
        Some(&observed) if !archive_observations[observed].archive_present => {
            Some((ExplanationRule::ArchiveReportedAbsent, SupportRef::Field {
                relation: FactRelation::ArchiveObservation,
                occurrence: observed,
                field: ExplainedField::ArchivePresent,
                value: Some(REPORTED_ABSENT_VALUE.to_owned()),
            }))
        }
        Some(_) => None,
    }
}

fn derive_archive_absence(
    snapshot: &ReleaseDependencyInput,
    meter: &mut StepMeter,
    explanations: &mut impl VecSink<Explanation>,
) -> Result<(), StepsExhausted> {
    let observations = effective_occurrences(&snapshot.archive_observations, |row| row.id.as_str(), meter)?;
    debug_assert!(observations.len() <= snapshot.archive_observations.len());
    for (expected, receipt) in snapshot.archive_receipts.iter().enumerate() {
        meter.charge()?;
        let Some((rule, evidence)) = archive_absence_evidence(receipt, &observations, &snapshot.archive_observations)
        else {
            continue;
        };
        meter.charge()?;
        let expectation = SupportRef::Field {
            relation: FactRelation::ArchiveExpectation,
            occurrence: expected,
            field: ExplainedField::ArchivePath,
            value: Some(receipt.archive_path.clone()),
        };
        explanations.push_item(Explanation {
            rule,
            subject: receipt.id.clone(),
            support: vec![expectation, evidence],
        });
    }
    debug_assert!(meter.used <= meter.max_steps);
    Ok(())
}
