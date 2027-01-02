//! Snapshot projection and the three rule strata: superseded, effective, and diagnostic heads.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn project(snapshot: &ReleaseDependencyInput, collections: CollectionDeclaration) -> Database {
    let mut database = Database::new();
    for (occurrence, row) in snapshot.dependencies.iter().enumerate() {
        insert(&mut database, DEPENDENCY_EXPECTATION, vec![
            Value::Occurrence(occurrence),
            Value::Text(row.manifest_dependency.clone()),
            Value::Text(row.source_coordinate.clone()),
            Value::Text(row.immutable_revision.clone()),
        ]);
    }
    for (occurrence, row) in snapshot.observations.iter().enumerate() {
        insert(&mut database, DEPENDENCY_OBSERVATION, vec![
            Value::Occurrence(occurrence),
            Value::Text(row.manifest_dependency.clone()),
            Value::optional(row.lock_source_coordinate.as_ref()),
            Value::optional(row.lock_revision.as_ref()),
        ]);
    }
    for (occurrence, row) in snapshot.registry_dependencies.iter().enumerate() {
        insert(&mut database, REGISTRY_EXPECTATION, vec![
            Value::Occurrence(occurrence),
            Value::Text(row.manifest_dependency.clone()),
            Value::Text(row.package_version.clone()),
            Value::Text(row.source_coordinate.clone()),
            Value::Text(row.checksum.clone()),
        ]);
    }
    for (occurrence, row) in snapshot.registry_observations.iter().enumerate() {
        insert(&mut database, REGISTRY_OBSERVATION, vec![
            Value::Occurrence(occurrence),
            Value::Text(row.manifest_dependency.clone()),
            Value::optional(row.lock_package_version.as_ref()),
            Value::optional(row.lock_source_coordinate.as_ref()),
            Value::optional(row.lock_checksum.as_ref()),
        ]);
    }
    for (occurrence, row) in snapshot.archive_receipts.iter().enumerate() {
        insert(&mut database, ARCHIVE_EXPECTATION, vec![
            Value::Occurrence(occurrence),
            Value::Text(row.id.clone()),
            Value::Text(row.archive_path.clone()),
        ]);
    }
    for (occurrence, row) in snapshot.archive_observations.iter().enumerate() {
        insert(&mut database, ARCHIVE_OBSERVATION, vec![
            Value::Occurrence(occurrence),
            Value::Text(row.id.clone()),
            Value::Flag(row.archive_present),
        ]);
    }
    for (relation, state) in collections.states() {
        if state == CollectionState::Completed {
            insert(&mut database, COMPLETED, vec![Value::Text(relation.label().to_owned())]);
        }
    }
    debug_assert_eq!(database.get(DEPENDENCY_EXPECTATION).map_or(0, |set| set.len()), snapshot.dependencies.len());
    debug_assert_eq!(database.get(ARCHIVE_EXPECTATION).map_or(0, |set| set.len()), snapshot.archive_receipts.len());
    database
}

/// `superseded(O) :- obs(O, K, ..), obs(O2, K, ..), O2 > O.` and `arc_seen(K) :- arc_obs(_, K, _).`
pub(super) fn superseded_rules() -> Vec<Rule> {
    let superseded = |head: &'static str, observation: &'static str, wildcards: usize| {
        let row = |occurrence: usize| {
            let mut terms = vec![var(occurrence), var(1)];
            terms.extend(core::iter::repeat_n(Term::Any, wildcards));
            atom(observation, terms)
        };
        rule(atom(head, vec![var(0)]), vec![row(0), row(2)], Vec::new(), vec![Constraint::Greater(2, 0)], 3)
    };
    let rules = vec![
        superseded(DEPENDENCY_SUPERSEDED, DEPENDENCY_OBSERVATION, 2),
        superseded(REGISTRY_SUPERSEDED, REGISTRY_OBSERVATION, 3),
        superseded(ARCHIVE_SUPERSEDED, ARCHIVE_OBSERVATION, 1),
        rule(
            atom(ARCHIVE_SEEN, vec![var(0)]),
            vec![atom(ARCHIVE_OBSERVATION, vec![Term::Any, var(0), Term::Any])],
            Vec::new(),
            Vec::new(),
            1,
        ),
    ];
    debug_assert_eq!(rules.len(), 4);
    debug_assert!(rules.iter().all(|item| item.variables >= 1));
    rules
}

/// `eff(O, ..) :- obs(O, ..), not superseded(O).` — the last occurrence wins, as in the validator.
pub(super) fn effective_rules() -> Vec<Rule> {
    let effective = |head: &'static str, observation: &'static str, superseded: &'static str, columns: usize| {
        let terms: Vec<Term> = (0..columns).map(var).collect();
        rule(
            atom(head, terms.clone()),
            vec![atom(observation, terms)],
            vec![atom(superseded, vec![var(0)])],
            Vec::new(),
            columns,
        )
    };
    vec![
        effective(DEPENDENCY_EFFECTIVE, DEPENDENCY_OBSERVATION, DEPENDENCY_SUPERSEDED, 4),
        effective(REGISTRY_EFFECTIVE, REGISTRY_OBSERVATION, REGISTRY_SUPERSEDED, 5),
        effective(ARCHIVE_EFFECTIVE, ARCHIVE_OBSERVATION, ARCHIVE_SUPERSEDED, 3),
    ]
}

struct DriftRuleSpec {
    head: &'static str,
    expectation: &'static str,
    observation: &'static str,
    width: usize,
    column: usize,
}

/// Variables: K=0, EO=1, OO=2, E=3, X=4.
fn drift_rule(spec: DriftRuleSpec) -> Rule {
    let row = |occurrence: usize, value: usize| {
        let mut terms = vec![var(occurrence), var(0)];
        terms.extend((2..spec.width).map(|index| if index == spec.column { var(value) } else { Term::Any }));
        terms
    };
    rule(
        atom(spec.head, (0..5).map(var).collect()),
        vec![atom(spec.expectation, row(1, 3)), atom(spec.observation, row(2, 4))],
        Vec::new(),
        vec![Constraint::NotEqual(3, 4)],
        5,
    )
}

pub(super) fn diagnostic_rules() -> Vec<Rule> {
    vec![
        drift_rule(DriftRuleSpec {
            head: GIT_LOCK_SOURCE,
            expectation: DEPENDENCY_EXPECTATION,
            observation: DEPENDENCY_EFFECTIVE,
            width: 4,
            column: 2,
        }),
        drift_rule(DriftRuleSpec {
            head: GIT_LOCK_REVISION,
            expectation: DEPENDENCY_EXPECTATION,
            observation: DEPENDENCY_EFFECTIVE,
            width: 4,
            column: 3,
        }),
        drift_rule(DriftRuleSpec {
            head: REGISTRY_LOCK_VERSION,
            expectation: REGISTRY_EXPECTATION,
            observation: REGISTRY_EFFECTIVE,
            width: 5,
            column: 2,
        }),
        drift_rule(DriftRuleSpec {
            head: REGISTRY_LOCK_SOURCE,
            expectation: REGISTRY_EXPECTATION,
            observation: REGISTRY_EFFECTIVE,
            width: 5,
            column: 3,
        }),
        drift_rule(DriftRuleSpec {
            head: REGISTRY_LOCK_CHECKSUM,
            expectation: REGISTRY_EXPECTATION,
            observation: REGISTRY_EFFECTIVE,
            width: 5,
            column: 4,
        }),
        // archive_absent(K, EO, P) :-
        //     arc_exp(EO, K, P), completed("archive-observation"), not arc_seen(K).
        rule(
            atom(ARCHIVE_ABSENT, vec![var(0), var(1), var(2)]),
            vec![
                atom(ARCHIVE_EXPECTATION, vec![var(1), var(0), var(2)]),
                atom(COMPLETED, vec![Term::Const(Value::Text(
                    FactRelation::ArchiveObservation.label().to_owned(),
                ))]),
            ],
            vec![atom(ARCHIVE_SEEN, vec![var(0)])],
            Vec::new(),
            3,
        ),
        // archive_reported_absent(K, EO, OO, P) :- arc_exp(EO, K, P), arc_eff(OO, K, false).
        rule(
            atom(ARCHIVE_REPORTED_ABSENT, vec![var(0), var(1), var(2), var(3)]),
            vec![
                atom(ARCHIVE_EXPECTATION, vec![var(1), var(0), var(3)]),
                atom(ARCHIVE_EFFECTIVE, vec![var(2), var(0), Term::Const(Value::Flag(false))]),
            ],
            Vec::new(),
            Vec::new(),
            4,
        ),
    ]
}
