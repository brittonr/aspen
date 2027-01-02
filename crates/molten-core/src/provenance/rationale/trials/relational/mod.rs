//! Minimal Datalog-style alternative measured against the structured Rust path (issue #11).
//!
//! Test-only: this is the comparison subject, not a production rule engine.
//! It projects one snapshot into set-valued relations whose first column is the
//! row occurrence (so set semantics cannot erase duplicate rows), then runs
//! stratified, non-recursive rules by naive bottom-up evaluation with
//! nested-loop joins until each stratum reaches a fixpoint. Derived heads carry
//! their supporting occurrences and values, which become the same
//! [`Explanation`] shape the Rust path produces.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod datalog;
mod strata;

use self::datalog::*;
use super::*;

const DEPENDENCY_EXPECTATION: &str = "dep_exp";
const DEPENDENCY_OBSERVATION: &str = "dep_obs";
const DEPENDENCY_SUPERSEDED: &str = "dep_superseded";
const DEPENDENCY_EFFECTIVE: &str = "dep_eff";
const REGISTRY_EXPECTATION: &str = "reg_exp";
const REGISTRY_OBSERVATION: &str = "reg_obs";
const REGISTRY_SUPERSEDED: &str = "reg_superseded";
const REGISTRY_EFFECTIVE: &str = "reg_eff";
const ARCHIVE_EXPECTATION: &str = "arc_exp";
const ARCHIVE_OBSERVATION: &str = "arc_obs";
const ARCHIVE_SUPERSEDED: &str = "arc_superseded";
const ARCHIVE_EFFECTIVE: &str = "arc_eff";
const ARCHIVE_SEEN: &str = "arc_seen";
const COMPLETED: &str = "completed";
const GIT_LOCK_SOURCE: &str = "git_lock_source";
const GIT_LOCK_REVISION: &str = "git_lock_revision";
const REGISTRY_LOCK_VERSION: &str = "registry_lock_version";
const REGISTRY_LOCK_SOURCE: &str = "registry_lock_source";
const REGISTRY_LOCK_CHECKSUM: &str = "registry_lock_checksum";
const ARCHIVE_ABSENT: &str = "archive_absent";
const ARCHIVE_REPORTED_ABSENT: &str = "archive_reported_absent";

type FieldSlot = (FactRelation, ExplainedField);

/// Drift heads: `(K, EO, OO, E, X)` with the rule and the expected/observed field slots.
const DRIFT_HEADS: [(&str, ExplanationRule, FieldSlot, FieldSlot); 5] = [
    (
        GIT_LOCK_SOURCE,
        ExplanationRule::GitLockSourceCoordinate,
        (FactRelation::DependencyExpectation, ExplainedField::SourceCoordinate),
        (FactRelation::DependencyObservation, ExplainedField::LockSourceCoordinate),
    ),
    (
        GIT_LOCK_REVISION,
        ExplanationRule::GitLockRevision,
        (FactRelation::DependencyExpectation, ExplainedField::ImmutableRevision),
        (FactRelation::DependencyObservation, ExplainedField::LockRevision),
    ),
    (
        REGISTRY_LOCK_VERSION,
        ExplanationRule::RegistryLockPackageVersion,
        (FactRelation::RegistryExpectation, ExplainedField::PackageVersion),
        (FactRelation::RegistryObservation, ExplainedField::LockPackageVersion),
    ),
    (
        REGISTRY_LOCK_SOURCE,
        ExplanationRule::RegistryLockSourceCoordinate,
        (FactRelation::RegistryExpectation, ExplainedField::SourceCoordinate),
        (FactRelation::RegistryObservation, ExplainedField::LockSourceCoordinate),
    ),
    (
        REGISTRY_LOCK_CHECKSUM,
        ExplanationRule::RegistryLockChecksum,
        (FactRelation::RegistryExpectation, ExplainedField::Checksum),
        (FactRelation::RegistryObservation, ExplainedField::LockChecksum),
    ),
];

/// Work and memory one pilot evaluation used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct PilotMetrics {
    pub(super) base_facts: usize,
    pub(super) derived_facts: usize,
    pub(super) materialized_text_bytes: usize,
    pub(super) steps: usize,
    pub(super) iterations: usize,
}

pub(super) struct PilotResult {
    pub(super) explanations: Vec<Explanation>,
    pub(super) metrics: PilotMetrics,
}

pub(super) struct PilotProgram {
    strata: Vec<Vec<Rule>>,
}

impl PilotProgram {
    pub(super) fn new() -> Self {
        Self {
            strata: vec![
                strata::superseded_rules(),
                strata::effective_rules(),
                strata::diagnostic_rules(),
            ],
        }
    }

    pub(super) fn explain(&self, snapshot: &ReleaseDependencyInput, collections: CollectionDeclaration) -> PilotResult {
        let mut database = strata::project(snapshot, collections);
        let mut metrics = PilotMetrics {
            base_facts: database.values().map(alloc::collections::BTreeSet::len).sum(),
            ..PilotMetrics::default()
        };
        for stratum in &self.strata {
            loop {
                metrics.iterations += 1;
                let mut has_changed = false;
                for rule in stratum {
                    for tuple in evaluate_rule(&database, rule, &mut metrics.steps) {
                        if database.entry(rule.head.relation).or_default().insert(tuple) {
                            metrics.derived_facts += 1;
                            has_changed = true;
                        }
                    }
                }
                if !has_changed {
                    break;
                }
            }
        }
        metrics.materialized_text_bytes =
            database.values().flatten().flat_map(|tuple| tuple.iter()).map(Value::text_bytes).sum();
        let mut explanations = derived_explanations(&database);
        explanations.sort();
        debug_assert!(metrics.iterations >= self.strata.len());
        debug_assert!(explanations.windows(2).all(|pair| pair[0] <= pair[1]));
        PilotResult { explanations, metrics }
    }
}

fn derived_explanations(database: &Database) -> Vec<Explanation> {
    let heads = DRIFT_HEADS.map(|(head, ..)| head).into_iter().chain([ARCHIVE_ABSENT, ARCHIVE_REPORTED_ABSENT]);
    let expected_max: usize = heads.map(|head| database.get(head).map_or(0, |set| set.len())).sum();
    let mut explanations = Vec::with_capacity(expected_max);
    for (head, rule, expected_slot, observed_slot) in DRIFT_HEADS {
        for tuple in database.get(head).into_iter().flatten() {
            if let [
                Value::Text(subject),
                Value::Occurrence(eo),
                Value::Occurrence(oo),
                expected,
                observed_value,
            ] = tuple.as_slice()
            {
                explanations.push(Explanation {
                    rule,
                    subject: subject.clone(),
                    support: vec![
                        field(expected_slot, *eo, expected),
                        field(observed_slot, *oo, observed_value),
                    ],
                });
            }
        }
    }
    for tuple in database.get(ARCHIVE_ABSENT).into_iter().flatten() {
        if let [Value::Text(subject), Value::Occurrence(eo), path] = tuple.as_slice() {
            explanations.push(Explanation {
                rule: ExplanationRule::ArchiveObservationAbsent,
                subject: subject.clone(),
                support: vec![
                    field((FactRelation::ArchiveExpectation, ExplainedField::ArchivePath), *eo, path),
                    SupportRef::Absent {
                        relation: FactRelation::ArchiveObservation,
                        key: subject.clone(),
                    },
                ],
            });
        }
    }
    for tuple in database.get(ARCHIVE_REPORTED_ABSENT).into_iter().flatten() {
        if let [Value::Text(subject), Value::Occurrence(eo), Value::Occurrence(oo), path] = tuple.as_slice() {
            explanations.push(Explanation {
                rule: ExplanationRule::ArchiveReportedAbsent,
                subject: subject.clone(),
                support: vec![
                    field((FactRelation::ArchiveExpectation, ExplainedField::ArchivePath), *eo, path),
                    field((FactRelation::ArchiveObservation, ExplainedField::ArchivePresent), *oo, &Value::Flag(false)),
                ],
            });
        }
    }
    debug_assert!(explanations.len() <= expected_max);
    debug_assert!(explanations.iter().all(|explanation| explanation.support.len() == 2));
    explanations
}

fn field(slot: FieldSlot, occurrence: usize, value: &Value) -> SupportRef {
    SupportRef::Field {
        relation: slot.0,
        occurrence,
        field: slot.1,
        value: match value {
            Value::Text(text) => Some(text.clone()),
            Value::Flag(flag) => Some(flag.to_string()),
            Value::Occurrence(_) | Value::Missing => None,
        },
    }
}
