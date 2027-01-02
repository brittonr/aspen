//! The coordinator's attempt collector: one position behind one prefix, same-view superquorums,
//! every active proposer's promise and acknowledgement, original-path fallback, and convergence.

type Collector = crate::acceleration::muster::AttemptCollector;
type Issue = crate::acceleration::muster::AttemptIssue;
type Scope = crate::acceleration::muster::AttemptScope;
type Decision = crate::quorate::StableViewDecision;
type Reason = crate::quorate::FallbackReason;
type Ack = crate::acceleration::accept::PositionedAcknowledgement;
type Path = crate::acceleration::tether::PathKind;

const COMMAND: &str = "put-a";
const FENCING_EPOCH: u64 = 5;
const FANOUT_BOUND: u32 = 5;
/// Per replica: no acknowledgement, the empty prefix at position 1, or one rival prefix at 2.
const ACK_STATES: u32 = 3;

fn submission(path: Path) -> crate::acceleration::tether::PathSubmission {
    crate::acceleration::tether::PathSubmission {
        path,
        operation: crate::acceleration::tether::CanonicalOperation {
            identity: crate::tests::support::operation(COMMAND),
            fencing_epoch: FENCING_EPOCH,
        },
        proposer_id: crate::tests::support::PROPOSER.to_owned(),
        acceleration_view: crate::tests::support::INITIAL_VIEW,
        base_view: crate::tests::support::INITIAL_VIEW,
    }
}

fn scope(node_count: usize) -> Scope {
    Scope {
        fast: submission(Path::Fast),
        original: submission(Path::Original),
        replicas: (0..node_count).map(crate::tests::support::replica).collect(),
        active_proposers: crate::tests::support::strings(&[crate::tests::support::PROPOSER]),
        promises: crate::tests::support::attempt(node_count).promises,
        is_original_path_available: true,
        fanout_bound: FANOUT_BOUND,
    }
}

struct AckPos(usize);

fn ack(index: usize, position: AckPos, prefix: &[&str]) -> Ack {
    let operation = crate::tests::support::operation(COMMAND);
    Ack {
        acknowledgement: crate::tests::support::acknowledgement(crate::tests::support::replica(index), &operation),
        position: position.0,
        prefix: prefix.iter().map(|command| crate::tests::support::operation(command)).collect(),
    }
}

fn collect(scope: Scope, acks: Vec<Ack>) -> Collector {
    let mut collector = Collector::new(scope).expect("bind attempt");
    for acknowledgement in acks {
        collector.observe_ack(acknowledgement).expect("admitted acknowledgement");
    }
    collector
}

/// `state` digit 1 acknowledges position 1 behind the empty prefix, digit 2 position 2 behind
/// `put-x`, digit 0 nothing.
fn split(node_count: usize, state: u32) -> Vec<(usize, usize)> {
    (0..node_count)
        .scan(state, |rest, index| {
            let digit = rest.checked_rem(ACK_STATES).expect("non-zero base");
            *rest = rest.checked_div(ACK_STATES).expect("non-zero base");
            Some((index, usize::try_from(digit).expect("digit")))
        })
        .filter(|(_, digit)| *digit != 0)
        .collect()
}

fn check_split(node_count: usize, state: u32) {
    let members = split(node_count, state);
    let acks = members
        .iter()
        .map(|(index, position)| {
            if *position == 1 {
                ack(*index, AckPos(1), &[])
            } else {
                ack(*index, AckPos(2), &["put-x"])
            }
        })
        .collect();
    let quorums = crate::tests::support::quorums(node_count);
    let collector = collect(scope(node_count), acks);
    // `FastCommit`: a superquorum acknowledged one position behind one prefix, the proposer among them.
    let committable = [1, 2].into_iter().find(|position| {
        let group: Vec<usize> = members.iter().filter(|(_, at)| at == position).map(|(index, _)| *index).collect();
        group.len() >= quorums.superquorum && group.contains(&0)
    });
    let commit = collector.fast_commit(quorums).map(|commit| commit.position);
    assert_eq!(commit, committable, "replicas {node_count} state {state}");
    let decision = collector.decide(quorums);
    assert_eq!(decision == Decision::FastCommitted, committable.is_some(), "{decision:?}");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn every_three_and_five_replica_prefix_split_fast_commits_exactly_with_a_proposer_superquorum() {
    for node_count in [crate::tests::support::THREE_NODES, crate::tests::support::FIVE_NODES] {
        let states = ACK_STATES.pow(u32::try_from(node_count).expect("small count"));
        for state in 0..states {
            check_split(node_count, state);
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn divergent_prefixes_fall_back_unless_the_proposer_group_is_a_superquorum() {
    let five = crate::tests::support::FIVE_NODES;
    let quorums = crate::tests::support::quorums(five);
    let rival = |index| ack(index, AckPos(2), &["put-x"]);
    let three_two = vec![
        ack(0, AckPos(1), &[]),
        ack(1, AckPos(1), &[]),
        ack(2, AckPos(1), &[]),
        rival(3),
        rival(4),
    ];
    assert_eq!(collect(scope(five), three_two).decide(quorums), Decision::Fallback(Reason::Conflict));
    let four_one = vec![
        ack(0, AckPos(1), &[]),
        ack(1, AckPos(1), &[]),
        ack(2, AckPos(1), &[]),
        ack(3, AckPos(1), &[]),
        rival(4),
    ];
    assert_eq!(collect(scope(five), four_one).decide(quorums), Decision::FastCommitted);
    let without_proposer = vec![
        rival(0),
        ack(1, AckPos(1), &[]),
        ack(2, AckPos(1), &[]),
        ack(3, AckPos(1), &[]),
        ack(4, AckPos(1), &[]),
    ];
    let missing = Decision::Fallback(Reason::MissingProposerAcknowledgement);
    assert_eq!(collect(scope(five), without_proposer).decide(quorums), missing);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn mixed_views_missing_promises_and_an_unavailable_original_path_fall_back() {
    let three = crate::tests::support::THREE_NODES;
    let quorums = crate::tests::support::quorums(three);
    let all = || (0..three).map(|index| ack(index, AckPos(1), &[])).collect::<Vec<_>>();
    let mut stale = all();
    stale[2].acknowledgement.acceleration_view = 0;
    assert_eq!(collect(scope(three), stale).decide(quorums), Decision::Fallback(Reason::MixedView));
    let mut unpromised = scope(three);
    unpromised.promises.clear();
    let missing = Decision::Fallback(Reason::MissingProposerPromise);
    assert_eq!(collect(unpromised, all()).decide(quorums), missing);
    let mut unavailable = scope(three);
    unavailable.is_original_path_available = false;
    let short = all().into_iter().take(2).collect();
    let decision = collect(unavailable, short).decide(quorums);
    assert_eq!(decision, Decision::Fallback(Reason::OriginalPathUnavailable));
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn attempts_bind_both_paths_and_refuse_outsiders_foreign_and_changed_acknowledgements() {
    let three = crate::tests::support::THREE_NODES;
    let mut drifted = scope(three);
    drifted.original.operation.identity.engine_epoch += 1;
    let mismatch = crate::acceleration::tether::DualPathIssue::FieldMismatch("engine epoch");
    assert_eq!(Collector::new(drifted), Err(Issue::DualPath(mismatch)));
    let mut narrow = scope(three);
    narrow.fanout_bound = 2;
    assert_eq!(Collector::new(narrow), Err(Issue::FanoutBoundExceeded));
    let mut collector = Collector::new(scope(three)).expect("bind attempt");
    assert_eq!(collector.observe_ack(ack(three, AckPos(1), &[])), Err(Issue::UnknownReplica));
    let mut foreign = ack(1, AckPos(1), &[]);
    foreign.acknowledgement.operation = crate::tests::support::operation("put-b");
    assert_eq!(collector.observe_ack(foreign), Err(Issue::OperationMismatch));
    let recorded = crate::acceleration::muster::AckObservation::Recorded;
    assert_eq!(collector.observe_ack(ack(1, AckPos(1), &[])), Ok(recorded));
    let duplicate = crate::acceleration::muster::AckObservation::Duplicate;
    assert_eq!(collector.observe_ack(ack(1, AckPos(1), &[])), Ok(duplicate));
    assert_eq!(collector.observe_ack(ack(1, AckPos(2), &["put-x"])), Err(Issue::ConflictingAcknowledgement));
}

/// Five replica logs acknowledge, one behind a rival command, and the fast commit converges once.
// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn replica_logs_fast_commit_through_the_collector_and_converge_once() {
    let five = crate::tests::support::FIVE_NODES;
    let mut collector = Collector::new(scope(five)).expect("bind attempt");
    for index in 0..five {
        let replica = crate::tests::support::replica(index);
        let mut log = crate::acceleration::accept::AcceptanceLog::open(super::accept::scope(&replica, 4), Vec::new());
        if index == five - 1 {
            super::accept::admit(&mut log, &crate::tests::acceleration::fixtures::put("x"));
        }
        let acceptance = super::accept::admit(&mut log, &crate::tests::acceleration::fixtures::put("a")).1;
        let crate::acceleration::accept::Acceptance::Acknowledged(acknowledgement) = acceptance else {
            panic!("independent command withheld");
        };
        collector.observe_ack(*acknowledgement).expect("record acknowledgement");
    }
    let quorums = crate::tests::support::quorums(five);
    let decision = collector.decide(quorums);
    assert_eq!(collector.fast_commit(quorums).map(|commit| commit.position), Some(1));
    let mut ledger = crate::quorate::ApplicationLedger::new();
    let fast = crate::acceleration::tether::converge_path_result(
        &mut ledger,
        collector.bound(),
        &collector.fast_result(&decision),
    );
    let committed = crate::acceleration::tether::NormalizedOutcome::Committed;
    assert_eq!(fast.expect("converge fast").map(|delivery| delivery.outcome), Some(committed));
    let original = crate::acceleration::tether::PathResult {
        submission: submission(Path::Original),
        outcome: committed,
    };
    let later = crate::acceleration::tether::converge_path_result(&mut ledger, collector.bound(), &original);
    assert_eq!(later, Ok(None), "the original path's later commit is suppressed");
}
