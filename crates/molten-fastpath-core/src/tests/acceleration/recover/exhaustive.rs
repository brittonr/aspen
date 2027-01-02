//! Exhaustive three- and five-replica recovery: the plan is an admissible `AgreeRecoverySet`
//! choice, `verify_plan` is exactly that predicate, every fast commit survives every recovery
//! quorum, and the threshold and quorum mutants are caught.

type Operation = crate::quorate::OperationIdentity;

const THREE: usize = crate::tests::support::THREE_NODES;
const FIVE: usize = crate::tests::support::FIVE_NODES;
const FOUR: usize = 4;

fn marker(base: &[Operation], extension: &[Operation]) -> crate::acceleration::recover::RecoveryMarker {
    crate::acceleration::recover::RecoveryMarker {
        kind: if extension.is_empty() {
            crate::acceleration::recover::MarkerKind::NoOp
        } else {
            crate::acceleration::recover::MarkerKind::Recovery
        },
        base_view: crate::tests::support::NEXT_VIEW,
        sealed_commands: base.len() + extension.len(),
    }
}

/// Every report multiset of every recovery-quorum size, against each base log.
fn for_each_quorum(node_count: usize, bases: &[Vec<Operation>], mut check: impl FnMut(&[&[Operation]], &[Operation])) {
    let all = super::orders(&super::commands(super::COMMANDS.len()));
    let majority = crate::tests::support::quorums(node_count).majority;
    for size in majority..=node_count {
        for multiset in super::multisets(super::MultisetSpec {
            bound: all.len(),
            pick_count: size,
        }) {
            let logs: Vec<&[Operation]> = multiset.iter().map(|index| all[*index].as_slice()).collect();
            for base in bases {
                check(&logs, base);
            }
        }
    }
}

fn short_bases() -> Vec<Vec<Operation>> {
    super::orders(&super::commands(super::COMMANDS.len()))
        .into_iter()
        .filter(|base| base.len() <= 1)
        .collect()
}

fn check_admissible(logs: &[&[Operation]], base: &[Operation], node_count: usize) {
    let quorums = super::quorums(node_count);
    let reports = super::reports(logs);
    let plan = crate::acceleration::recover::plan_recovery(&reports, base, &quorums).expect("plan");
    let universe = super::commands(super::COMMANDS.len());
    let choices = super::admissible(logs, base, &universe, super::threshold(node_count));
    assert!(choices.contains(&plan.ordered), "plan {:?} outside {choices:?}", plan.ordered);
    assert_eq!(plan.marker, marker(base, &plan.ordered));
    let evidence = crate::acceleration::recover::RecoveryEvidence {
        reports: &reports,
        base_log: base,
        quorums: &quorums,
    };
    assert_eq!(crate::acceleration::recover::verify_plan(&plan, evidence), Ok(()));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn every_three_and_five_replica_plan_is_an_admissible_tla_choice() {
    let all_bases = super::orders(&super::commands(super::COMMANDS.len()));
    for_each_quorum(THREE, &all_bases, |logs, base| check_admissible(logs, base, THREE));
    for_each_quorum(FIVE, &short_bases(), |logs, base| check_admissible(logs, base, FIVE));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn verify_plan_accepts_exactly_the_admissible_three_replica_orders() {
    let universe = super::commands(super::COMMANDS.len());
    let quorums = super::quorums(THREE);
    for_each_quorum(THREE, &short_bases(), |logs, base| {
        let reports = super::reports(logs);
        let evidence = crate::acceleration::recover::RecoveryEvidence {
            reports: &reports,
            base_log: base,
            quorums: &quorums,
        };
        let choices = super::admissible(logs, base, &universe, super::threshold(THREE));
        let fresh: Vec<Operation> = universe.iter().filter(|command| !base.contains(command)).cloned().collect();
        for extension in super::orders(&fresh) {
            let plan = crate::acceleration::recover::RecoveryPlan {
                marker: marker(base, &extension),
                ordered: extension,
            };
            let verdict = crate::acceleration::recover::verify_plan(&plan, evidence);
            assert_eq!(verdict.is_ok(), choices.contains(&plan.ordered), "{:?}: {verdict:?}", plan.ordered);
        }
    });
}

struct RecoverabilitySpec {
    node_count: usize,
    command_count: usize,
}

struct MaskSpec {
    node_count: usize,
    majority: usize,
}

/// Every log assignment, proposer, base prefix of the proposer's order, and recovery quorum.
/// Returns how many cases held a fast commit beyond the base log.
fn check_recoverability(spec: RecoverabilitySpec) -> usize {
    let all = super::orders(&super::commands(spec.command_count));
    let quorums = crate::tests::support::quorums(spec.node_count);
    let mut beyond_base = 0;
    for multiset in super::multisets(super::MultisetSpec {
        bound: all.len(),
        pick_count: spec.node_count,
    }) {
        let logs: Vec<&[Operation]> = multiset.iter().map(|index| all[*index].as_slice()).collect();
        for proposer in &logs {
            beyond_base += check_proposer(&logs, proposer, quorums);
        }
    }
    beyond_base
}

/// Recovery masks of `spec.node_count` replicas with at least a quorum of members.
fn recovery_masks(spec: MaskSpec) -> impl Iterator<Item = u32> {
    (0_u32..1 << spec.node_count)
        .filter(move |mask| usize::try_from(mask.count_ones()).expect("small count") >= spec.majority)
}

fn check_proposer(logs: &[&[Operation]], proposer: &[Operation], quorums: crate::envelope::DerivedQuorums) -> usize {
    assert!(!logs.is_empty());
    let fast = super::fast_chosen(logs, proposer, quorums.superquorum);
    let mut beyond_base = 0;
    for base_length in 0..=proposer.len() {
        let base = &proposer[..base_length];
        let based = (1..=base_length).map(|position| (position, base[position - 1].clone()));
        let chosen: Vec<(usize, Operation)> = fast.iter().cloned().chain(based).collect();
        beyond_base += usize::from(fast.iter().any(|(position, _)| *position > base_length));
        for mask in recovery_masks(MaskSpec {
            node_count: logs.len(),
            majority: quorums.majority,
        }) {
            let quorum: Vec<&[Operation]> =
                (0..logs.len()).filter(|index| mask & (1 << index) != 0).map(|index| logs[index]).collect();
            let recovered = super::planned(&quorum, base, logs.len());
            assert!(super::recovers(&chosen, &recovered), "{chosen:?} lost from {recovered:?}");
        }
    }
    beyond_base
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn every_fast_commit_survives_every_three_and_five_replica_recovery_quorum() {
    assert!(
        check_recoverability(RecoverabilitySpec {
            node_count: THREE,
            command_count: super::COMMANDS.len(),
        }) > 0
    );
    assert!(
        check_recoverability(RecoverabilitySpec {
            node_count: FIVE,
            command_count: 2,
        }) > 0
    );
}

/// Mutant: a threshold one below `RecoveryThreshold` extends past what the specification admits.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_threshold_one_below_the_recovery_threshold_is_caught_by_the_reference_model() {
    let universe = super::commands(super::COMMANDS.len());
    let mut killed = 0_usize;
    for_each_quorum(FIVE, &short_bases(), |logs, base| {
        let threshold = super::threshold(FIVE);
        let mutant = crate::acceleration::recover::extend_supported(logs, base, threshold - 1);
        killed += usize::from(!super::admissible(logs, base, &universe, threshold).contains(&mutant));
    });
    assert!(killed > 0, "the threshold mutant survived every five-replica case");
}

/// Mutant: four replicas with a two-replica recovery quorum
/// (`ConsensusFastPathFourReplicaSmallQuorum`).
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn an_undersized_recovery_quorum_is_refused_and_would_lose_a_fast_commit() {
    let small = crate::acceleration::recover::RecoveryQuorums {
        replicas: (0..FOUR).map(crate::tests::support::replica).collect(),
        quorums: crate::envelope::DerivedQuorums {
            majority: 2,
            superquorum: 3,
            tolerated_failures: 1,
            fast_path_requires_every_replica: false,
        },
    };
    let ambiguous = crate::succession::RecoveryIssue::AmbiguousRecoveryThreshold;
    assert_eq!(crate::acceleration::recover::recovery_threshold(&small), Err(ambiguous));
    let [a, b] = [super::commands(2)[0].clone(), super::commands(2)[1].clone()];
    let (committed, rival) = (vec![b], vec![a]);
    let logs = [
        committed.as_slice(),
        committed.as_slice(),
        committed.as_slice(),
        rival.as_slice(),
    ];
    let fast = super::fast_chosen(&logs, &committed, small.quorums.superquorum);
    assert_eq!(fast.len(), 1, "three of four replicas fast-commit the proposer's command");
    let quorum = [committed.as_slice(), rival.as_slice()];
    let refused = crate::acceleration::recover::plan_recovery(&super::reports(&quorum), &[], &small);
    assert_eq!(refused, Err(ambiguous));
    let mutant = crate::acceleration::recover::extend_supported(&quorum, &[], 1);
    assert!(!super::recovers(&fast, &mutant), "the undersized quorum kept {fast:?}");
}
