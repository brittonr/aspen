//! Bounded Hegel draws of five-replica recovery over three commands, the space the exhaustive
//! five-replica recoverability test covers only with two: the plan is an admissible
//! `AgreeRecoverySet` choice and keeps every fast commit of the proposer's order.

type Operation = crate::quorate::OperationIdentity;

const FIVE: usize = crate::tests::support::FIVE_NODES;

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[hegel::test(test_cases = 128)]
fn hegel_five_replica_recovery_matches_the_reference_model(tc: hegel::TestCase) {
    let universe = super::commands(super::COMMANDS.len());
    let all = super::orders(&universe);
    let last = all.len() - 1;
    let logs: Vec<&[Operation]> = (0..FIVE)
        .map(|_| all[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(last))].as_slice())
        .collect();
    let quorums = crate::tests::support::quorums(FIVE);
    let masks: Vec<u32> = (0_u32..1 << FIVE)
        .filter(|mask| usize::try_from(mask.count_ones()).expect("small count") >= quorums.majority)
        .collect();
    let members = tc.draw(hegel::generators::sampled_from(masks));
    let quorum: Vec<&[Operation]> =
        (0..FIVE).filter(|index| members & (1 << index) != 0).map(|index| logs[index]).collect();
    let proposer = logs[0];
    let base_length = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(proposer.len()));
    let base = &proposer[..base_length];
    let recovered = super::planned(&quorum, base, FIVE);
    let choices = super::admissible(&quorum, base, &universe, super::threshold(FIVE));
    assert!(choices.contains(&recovered[base_length..].to_vec()), "{recovered:?} outside {choices:?}");
    let based = (1..=base_length).map(|position| (position, base[position - 1].clone()));
    let chosen: Vec<(usize, Operation)> =
        super::fast_chosen(&logs, proposer, quorums.superquorum).into_iter().chain(based).collect();
    assert!(super::recovers(&chosen, &recovered), "{chosen:?} lost from {recovered:?}");
}
