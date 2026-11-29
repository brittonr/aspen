//! The extension-owned conflict-classifier contract: independent and fallback fixtures, and the
//! false-non-conflict, schema-drift, and unresolved alias/range negatives.

type Decision = crate::acceleration::charter::BoundDecision;
type Cause = crate::acceleration::charter::FallbackCause;
type Command = crate::acceleration::charter::BoundCommand;
type Relation = crate::acceleration::charter::ExpectedRelation;
type Finding = crate::acceleration::charter::FixtureFinding;

fn alias(name: &str) -> Command {
    super::fixtures::command("alias", crate::commute::CommandShape::Alias { alias: name.to_owned() })
}

fn range() -> Command {
    super::fixtures::command("range", crate::commute::CommandShape::Range {
        start: "a".to_owned(),
        end: "z".to_owned(),
    })
}

fn pair(left: &Command, right: &Command) -> Decision {
    crate::acceleration::charter::classify_bound(&super::fixtures::contract(), left, right)
}

fn against(candidate: &Command, inflight: &[Command]) -> Decision {
    let contract = super::fixtures::contract();
    crate::acceleration::charter::classify_inflight(&contract, candidate, inflight, super::fixtures::inflight_bound())
}

fn fixture(
    name: &str,
    left: Command,
    right: Command,
    expected: Relation,
) -> crate::acceleration::charter::ConflictFixture {
    crate::acceleration::charter::ConflictFixture {
        name: name.to_owned(),
        left,
        right,
        expected,
    }
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn distinct_point_keys_are_independent_and_same_keys_conflict() {
    let (put_a, get_b) = (super::fixtures::put("a"), super::fixtures::get("b"));
    assert_eq!(pair(&put_a, &get_b), Decision::Independent);
    assert_eq!(pair(&put_a, &super::fixtures::get("a")), Decision::Conflict);
    assert_eq!(against(&put_a, &[get_b.clone(), super::fixtures::put("c")]), Decision::Independent);
    assert_eq!(against(&put_a, &[get_b, super::fixtures::get("a")]), Decision::Conflict);
}

/// Independence permits a fast attempt; it does not commit one. The attempt still needs its
/// same-view superquorum and proposer promises.
// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn independence_without_a_superquorum_still_falls_back() {
    let decision = against(&super::fixtures::put("a"), &[super::fixtures::get("b")]);
    let mut attempt = crate::tests::support::attempt(crate::tests::support::THREE_NODES);
    attempt.conflict_free = decision == Decision::Independent;
    attempt.acknowledgements.pop();
    assert_eq!(
        crate::quorate::evaluate_stable_view(
            &attempt,
            crate::tests::support::quorums(crate::tests::support::THREE_NODES)
        ),
        crate::quorate::StableViewDecision::Fallback(crate::quorate::FallbackReason::InsufficientAcknowledgements)
    );
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn schema_drift_falls_back_before_classification() {
    let mut drifted = super::fixtures::put("b");
    drifted.command_schema_ref = "molten-kv-command-v2".to_owned();
    assert_eq!(pair(&super::fixtures::put("a"), &drifted), Decision::Fallback(Cause::SchemaDrift));
    let mut other_application = super::fixtures::put("b");
    other_application.application_schema_ref = "other-application".to_owned();
    assert_eq!(against(&other_application, &[]), Decision::Fallback(Cause::SchemaDrift));
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn unresolved_aliases_ranges_and_unknown_shapes_fall_back_even_alone() {
    let unresolved = Decision::Fallback(Cause::UnresolvedShape);
    let put_a = super::fixtures::put("a");
    assert_eq!(pair(&put_a, &alias("a-alias")), unresolved);
    assert_eq!(pair(&range(), &put_a), unresolved);
    let unknown = super::fixtures::command("unknown", crate::commute::CommandShape::Unknown {
        schema_ref: "opaque".to_owned(),
    });
    assert_eq!(against(&unknown, &[]), unresolved);
    assert_eq!(against(&put_a, &[range()]), unresolved);
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn an_invalid_contract_or_over_bound_inflight_set_falls_back() {
    let mut contract = super::fixtures::contract();
    let put_a = super::fixtures::put("a");
    let inflight = [super::fixtures::get("b"), super::fixtures::get("c")];
    assert_eq!(
        crate::acceleration::charter::classify_inflight(&contract, &put_a, &inflight, 1),
        Decision::Fallback(Cause::InflightBoundExceeded)
    );
    contract.version = 2;
    contract.owner_extension_ref = String::new();
    assert_eq!(crate::acceleration::charter::validate_classifier_contract(&contract), vec![
        crate::acceleration::charter::ClassifierContractIssue::EmptyField("owner extension ref"),
        crate::acceleration::charter::ClassifierContractIssue::UnsupportedVersion,
    ]);
    assert_eq!(
        crate::acceleration::charter::classify_bound(&contract, &put_a, &super::fixtures::get("b")),
        Decision::Fallback(Cause::InvalidContract)
    );
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn matching_fixtures_cover_every_relation() {
    let contract = super::fixtures::contract();
    let fixtures = [
        fixture("distinct-keys", super::fixtures::put("a"), super::fixtures::get("b"), Relation::Independent),
        fixture("same-key", super::fixtures::put("a"), super::fixtures::get("a"), Relation::Conflict),
        fixture("range", super::fixtures::put("a"), range(), Relation::Fallback),
    ];
    let report = crate::acceleration::charter::verify_conflict_fixtures(&contract, &fixtures);
    assert!(report.is_complete(), "{report:?}");
    assert!(!crate::acceleration::charter::verify_conflict_fixtures(&contract, &fixtures[..2]).is_complete());
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn false_non_conflict_and_unsafe_independence_fixtures_are_findings() {
    let contract = super::fixtures::contract();
    let fixtures = [
        fixture(
            "claims-same-key-independent",
            super::fixtures::put("a"),
            super::fixtures::put("a"),
            Relation::Independent,
        ),
        fixture(
            "expects-hidden-dependency",
            super::fixtures::put("a"),
            super::fixtures::get("b"),
            Relation::Conflict,
        ),
        fixture("alias-as-conflict", super::fixtures::put("a"), alias("a"), Relation::Conflict),
    ];
    let report = crate::acceleration::charter::verify_conflict_fixtures(&contract, &fixtures);
    assert_eq!(report.findings, vec![
        Finding::UnsafeIndependence("expects-hidden-dependency".to_owned()),
        Finding::RefutedIndependence("claims-same-key-independent".to_owned()),
        Finding::RelationMismatch("alias-as-conflict".to_owned()),
    ]);
    assert!(!report.is_complete());
}
