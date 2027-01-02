//! The replica's fast acceptance log: durability before acknowledgement, positions for every
//! accepted command, conflict and in-flight withholding, pause, install, and durable restart.

type Log = crate::acceleration::accept::AcceptanceLog;
type Issue = crate::acceleration::accept::AcceptanceIssue;
type Acceptance = crate::acceleration::accept::Acceptance;
type Cause = crate::acceleration::accept::WithholdCause;
type Command = crate::acceleration::charter::BoundCommand;
type Persisted = crate::acceleration::accept::PersistedAcceptance;
type Operation = crate::quorate::OperationIdentity;

const DURABILITY_REF: &str = "redb:fast-acceptance/written";

pub(super) fn scope(replica_id: &str, inflight_bound: u32) -> crate::acceleration::accept::AcceptanceScope {
    crate::acceleration::accept::AcceptanceScope {
        replica_id: replica_id.to_owned(),
        acceleration_view: crate::tests::support::INITIAL_VIEW,
        base_view: crate::tests::support::INITIAL_VIEW,
        contract: crate::tests::acceleration::fixtures::contract(),
        inflight_bound,
    }
}

fn open(inflight_bound: u32) -> Log {
    Log::open(scope(crate::tests::support::PROPOSER, inflight_bound), Vec::new())
}

pub(super) fn operation_of(command: &Command) -> Operation {
    crate::tests::support::operation(&command.command_ref)
}

pub(super) fn persisted(record: crate::acceleration::accept::AcceptanceRecord) -> Persisted {
    Persisted {
        record,
        durability_ref: DURABILITY_REF.to_owned(),
    }
}

/// Stage, persist, and accept one command, returning the persisted record with the outcome.
pub(super) fn admit(log: &mut Log, command: &Command) -> (Persisted, Acceptance) {
    let record = log.stage(&operation_of(command), command).expect("stage acceptance");
    let durable = persisted(record);
    let acceptance = log.accept(&durable).expect("accept durable record");
    (durable, acceptance)
}

fn acknowledged(acceptance: Acceptance) -> crate::acceleration::accept::PositionedAcknowledgement {
    match acceptance {
        Acceptance::Acknowledged(acknowledgement) => *acknowledgement,
        Acceptance::Withheld { position, cause } => panic!("withheld at {position}: {cause:?}"),
    }
}

fn put(key: &str) -> Command {
    crate::tests::acceleration::fixtures::put(key)
}

struct ConflictingPutSpec<'a> {
    command_ref: &'a str,
    key: &'a str,
}

fn conflicting_put(spec: ConflictingPutSpec<'_>) -> Command {
    crate::tests::acceleration::fixtures::command(spec.command_ref, crate::commute::CommandShape::Put {
        key: spec.key.to_owned(),
        value_ref: "other-value".to_owned(),
    })
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn acknowledgement_requires_the_durable_record_of_the_staged_acceptance() {
    let mut log = open(crate::tests::acceleration::fixtures::inflight_bound());
    let command = put("a");
    let record = log.stage(&operation_of(&command), &command).expect("stage");
    let undurable = Persisted {
        record: record.clone(),
        durability_ref: " ".to_owned(),
    };
    assert_eq!(log.accept(&undurable), Err(Issue::NotDurable));
    let mut moved = persisted(record.clone());
    moved.record.position = 2;
    assert_eq!(log.accept(&moved), Err(Issue::StaleRecord));
    let mut forged = persisted(record.clone());
    forged.record.decision = crate::acceleration::accept::AcknowledgementDecision::Withhold(Cause::Conflict);
    assert_eq!(log.accept(&forged), Err(Issue::StaleRecord));
    assert!(log.accepted().is_empty(), "a refused record takes no position");
    let acknowledgement = acknowledged(log.accept(&persisted(record.clone())).expect("durable"));
    assert_eq!((acknowledgement.position, acknowledgement.prefix.len()), (1, 0));
    assert_eq!(acknowledgement.acknowledgement.operation, operation_of(&command));
    assert_eq!(log.accept(&persisted(record)), Err(Issue::AlreadyAccepted));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn withheld_commands_keep_their_position_in_every_later_prefix() {
    let mut log = open(crate::tests::acceleration::fixtures::inflight_bound());
    let first = put("a");
    let rival = conflicting_put(ConflictingPutSpec {
        command_ref: "put-a-again",
        key: "a",
    });
    let other = put("b");
    admit(&mut log, &first);
    let (_, withheld) = admit(&mut log, &rival);
    assert_eq!(withheld, Acceptance::Withheld {
        position: 2,
        cause: Cause::Conflict,
    });
    let acknowledgement = acknowledged(admit(&mut log, &other).1);
    assert_eq!(acknowledgement.position, 3);
    assert_eq!(acknowledgement.prefix, vec![operation_of(&first), operation_of(&rival)]);
    log.observe_committed(&operation_of(&first));
    log.observe_committed(&operation_of(&rival));
    let later = conflicting_put(ConflictingPutSpec {
        command_ref: "put-a-later",
        key: "a",
    });
    assert_eq!(acknowledged(admit(&mut log, &later).1).position, 4);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn the_inflight_bound_withholds_until_commits_release_the_window() {
    let mut log = open(1);
    let first = put("a");
    acknowledged(admit(&mut log, &first).1);
    let second = put("b");
    let over = admit(&mut log, &second).1;
    let exceeded = crate::acceleration::charter::FallbackCause::InflightBoundExceeded;
    assert_eq!(over, Acceptance::Withheld {
        position: 2,
        cause: Cause::Fallback(exceeded),
    });
    log.observe_committed(&operation_of(&first));
    let still = admit(&mut log, &put("c")).1;
    assert!(matches!(still, Acceptance::Withheld { .. }), "the withheld `b` is still uncommitted");
    log.observe_committed(&operation_of(&second));
    log.observe_committed(&operation_of(&put("c")));
    assert_eq!(acknowledged(admit(&mut log, &put("d")).1).position, 4);
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn schema_drift_and_unresolved_shapes_are_withheld_before_acknowledgement() {
    let mut log = open(crate::tests::acceleration::fixtures::inflight_bound());
    let mut drifted = put("a");
    drifted.command_schema_ref = "molten-kv-command-v2".to_owned();
    let alias = crate::tests::acceleration::fixtures::command("alias-a", crate::commute::CommandShape::Alias {
        alias: "a".to_owned(),
    });
    let drift = crate::acceleration::charter::FallbackCause::SchemaDrift;
    let unresolved = crate::acceleration::charter::FallbackCause::UnresolvedShape;
    assert_eq!(admit(&mut log, &drifted).1, Acceptance::Withheld {
        position: 1,
        cause: Cause::Fallback(drift),
    });
    assert_eq!(admit(&mut log, &alias).1, Acceptance::Withheld {
        position: 2,
        cause: Cause::Fallback(unresolved),
    });
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn pause_reports_the_whole_order_and_install_resumes_after_the_recovered_prefix() {
    let mut log = open(crate::tests::acceleration::fixtures::inflight_bound());
    let wrong = crate::tests::support::operation("put-z");
    assert_eq!(log.stage(&wrong, &put("a")), Err(Issue::CommandMismatch));
    admit(&mut log, &put("a"));
    admit(&mut log, &put("b"));
    assert_eq!(log.pause(crate::tests::support::INITIAL_VIEW), Err(Issue::ViewMismatch));
    let report = log.pause(crate::tests::support::NEXT_VIEW).expect("join the next view");
    assert_eq!(report.accepted, log.accepted());
    assert_eq!(report.base_view, crate::tests::support::NEXT_VIEW);
    let command = put("c");
    assert_eq!(log.stage(&operation_of(&command), &command), Err(Issue::Paused));
    let later_view = crate::tests::support::NEXT_VIEW + 1;
    assert_eq!(log.install(later_view, report.accepted.clone()), Err(Issue::ViewMismatch));
    log.install(crate::tests::support::NEXT_VIEW, report.accepted).expect("install recovered order");
    let acknowledgement = acknowledged(admit(&mut log, &command).1);
    assert_eq!((acknowledgement.position, acknowledgement.prefix.len()), (3, 0));
    let views = (acknowledgement.acknowledgement.acceleration_view, acknowledgement.acknowledgement.base_view);
    assert_eq!(views, (crate::tests::support::NEXT_VIEW, crate::tests::support::NEXT_VIEW));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn restore_rebuilds_the_durable_order_without_acknowledging() {
    let bound = 1;
    let mut log = open(bound);
    let records: Vec<Persisted> = ["a", "b", "c"].iter().map(|key| admit(&mut log, &put(key)).0).collect();
    let restore =
        |records: &[Persisted]| Log::restore(scope(crate::tests::support::PROPOSER, bound), Vec::new(), records);
    assert_eq!(restore(&records).expect("restore durable records").accepted(), log.accepted());
    assert_eq!(restore(&records[1..]), Err(Issue::StaleRecord));
    let mut undurable = records.clone();
    undurable[0].durability_ref.clear();
    assert_eq!(restore(&undurable), Err(Issue::NotDurable));
}
