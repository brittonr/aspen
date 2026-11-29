//! Dual-path identity binding, at-most-once convergence, transparent fallback, and the absence of
//! engine internals from what the extension observes.

type Issue = crate::acceleration::tether::DualPathIssue;
type Outcome = crate::acceleration::tether::NormalizedOutcome;
type Path = crate::acceleration::tether::PathKind;
type Operation = crate::acceleration::tether::CanonicalOperation;
type PathResult = crate::acceleration::tether::PathResult;
type Delivery = crate::acceleration::tether::ExtensionDelivery;
type Ledger = crate::quorate::ApplicationLedger;
type OperationMutation = fn(&mut Operation);

const FENCING_EPOCH: u64 = 5;
const LATER_VIEW: u64 = 3;

fn canonical() -> Operation {
    Operation {
        identity: crate::tests::support::operation("command-a"),
        fencing_epoch: FENCING_EPOCH,
    }
}

fn submission(path: Path) -> crate::acceleration::tether::PathSubmission {
    crate::acceleration::tether::PathSubmission {
        path,
        operation: canonical(),
        proposer_id: crate::tests::support::PROPOSER.to_owned(),
        acceleration_view: crate::tests::support::INITIAL_VIEW,
        base_view: crate::tests::support::INITIAL_VIEW,
    }
}

fn result(path: Path, outcome: Outcome) -> PathResult {
    PathResult {
        submission: submission(path),
        outcome,
    }
}

fn converge(ledger: &mut Ledger, result: &PathResult) -> Result<Option<Delivery>, Issue> {
    crate::acceleration::tether::converge_path_result(ledger, &canonical(), result)
}

fn bind(
    fast: &crate::acceleration::tether::PathSubmission,
    original: &crate::acceleration::tether::PathSubmission,
) -> Result<Operation, Issue> {
    crate::acceleration::tether::bind_dual_path(fast, original)
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn both_paths_bind_one_canonical_operation() {
    assert_eq!(bind(&submission(Path::Fast), &submission(Path::Original)), Ok(canonical()));
    assert_eq!(bind(&submission(Path::Original), &submission(Path::Fast)), Err(Issue::PathRole));
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn every_identity_field_mismatch_is_named() {
    let cases: [(OperationMutation, &str); 11] = [
        (|operation| operation.identity.command_ref = "command-b".to_owned(), "command"),
        (|operation| operation.identity.session_ref = "session-b".to_owned(), "session"),
        (|operation| operation.identity.session_sequence += 1, "session sequence"),
        (|operation| operation.identity.group_ref = "group-b".to_owned(), "group"),
        (|operation| operation.identity.extension_generation += 1, "extension generation"),
        (|operation| operation.identity.application_schema_ref = "schema-b".to_owned(), "application schema"),
        (|operation| operation.identity.policy_ref = "policy-b".to_owned(), "policy"),
        (|operation| operation.identity.authority_ref = "authority-b".to_owned(), "authority"),
        (|operation| operation.identity.resource_ref = "resource-b".to_owned(), "resource"),
        (|operation| operation.identity.engine_epoch += 1, "engine epoch"),
        (|operation| operation.fencing_epoch += 1, "fencing epoch"),
    ];
    for (mutate, field) in cases {
        let mut original = submission(Path::Original);
        mutate(&mut original.operation);
        assert_eq!(bind(&submission(Path::Fast), &original), Err(Issue::FieldMismatch(field)));
        let mut ledger = Ledger::new();
        let drifted = PathResult {
            submission: original,
            outcome: Outcome::Committed,
        };
        assert_eq!(converge(&mut ledger, &drifted), Err(Issue::FieldMismatch(field)));
        assert_eq!(ledger.applied_operations().count(), 0);
    }
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn a_fast_commit_then_an_original_commit_applies_once() {
    let mut ledger = Ledger::new();
    let first = converge(&mut ledger, &result(Path::Fast, Outcome::Committed));
    let expected = Delivery {
        operation: crate::tests::support::operation("command-a"),
        outcome: Outcome::Committed,
    };
    assert_eq!(first, Ok(Some(expected)));
    assert_eq!(converge(&mut ledger, &result(Path::Original, Outcome::Committed)), Ok(None));
    assert_eq!(converge(&mut ledger, &result(Path::Original, Outcome::Uncertain)), Ok(None));
    assert_eq!(ledger.applied_operations().count(), 1);
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn a_failed_fast_attempt_falls_back_transparently() {
    let mut ledger = Ledger::new();
    for outcome in [Outcome::Retryable, Outcome::Uncertain, Outcome::Denied] {
        assert_eq!(converge(&mut ledger, &result(Path::Fast, outcome)), Ok(None));
    }
    let delivered = converge(&mut ledger, &result(Path::Original, Outcome::Committed));
    assert_eq!(delivered.map(|delivery| delivery.map(|row| row.outcome)), Ok(Some(Outcome::Committed)));

    let mut denied_ledger = Ledger::new();
    let denied = converge(&mut denied_ledger, &result(Path::Original, Outcome::Denied));
    assert_eq!(denied.map(|delivery| delivery.map(|row| row.outcome)), Ok(Some(Outcome::Denied)));
    assert_eq!(denied_ledger.applied_operations().count(), 0);
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn a_session_retry_with_another_command_is_rejected() {
    let mut ledger = Ledger::new();
    let mut earlier = crate::tests::support::operation("command-z");
    earlier.session_sequence = canonical().identity.session_sequence;
    assert!(ledger.converge(&earlier).is_ok());
    assert_eq!(converge(&mut ledger, &result(Path::Fast, Outcome::Committed)), Err(Issue::ConflictingSessionRetry));
}

/// Two groups commit the same operation through different paths, proposers, and views; the
/// extension deliveries are identical, so nothing engine-specific reaches the extension.
// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn deliveries_do_not_reveal_the_winning_path_proposer_or_view() {
    let fast = result(Path::Fast, Outcome::Committed);
    let mut original = result(Path::Original, Outcome::Committed);
    original.submission.proposer_id = crate::tests::support::replica(2);
    original.submission.acceleration_view = LATER_VIEW;
    original.submission.base_view = LATER_VIEW;
    let from_fast = converge(&mut Ledger::new(), &fast);
    let from_original = converge(&mut Ledger::new(), &original);
    assert!(matches!(from_fast, Ok(Some(_))));
    assert_eq!(from_fast, from_original);
}
