//! Availability under crash-stop. At three replicas the fast path needs every replica: with one
//! replica killed no put commits fast, yet the base majority keeps committing every put on the
//! original path. At five replicas the fast path survives one loss (four acknowledgements reach
//! the superquorum) and is lost at the second, while the base majority of three still commits.

use super::super::*;

type Put = super::super::codec::script::Put;

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.profile]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_processes_lose_the_fast_path_with_one_replica_down_and_keep_committing() {
    let [a, b, c] = [VOTERS[0], VOTERS[1], VOTERS[2]];
    let mut cluster = super::super::cluster::Ensemble::start(
        "fastpath-live-availability-three",
        THREE_STATIC_VOTERS,
        super::super::codec::script::Shell::Admitted,
    );
    cluster.elect(a);
    cluster.set(a, super::super::codec::script::Switch::FastFirst, true);
    let whole = Put::new("three-whole", PutKey("k1"));
    assert!(cluster.put(a, &whole).is_before_base_commit, "fast with every replica up");
    let settled = cluster.settle(a);
    assert!(settled[a].shell.is_every_replica_required, "the three-replica fast path needs every replica");

    cluster.set(a, super::super::codec::script::Switch::FastFirst, false);
    cluster.crash(c);
    let degraded = Put::new("three-degraded", PutKey("k2"));
    let reply = cluster.put(a, &degraded);
    assert_eq!(reply.outcome, "committed", "the base majority keeps committing");
    assert!(!reply.is_before_base_commit, "no fast commit with a replica down");
    let settled = cluster.settle(a);
    assert_eq!(settled[a].shell.counters.fast_commits, 1, "only the put before the loss committed fast");
    assert_eq!(settled.keys().copied().collect::<Vec<_>>(), vec![a, b]);
    super::steps::assert_converged(&settled, &super::steps::refs(&[&whole, &degraded]));
    super::steps::assert_shells_healthy(&cluster.stop());
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.profile]
// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn five_processes_keep_the_fast_path_through_one_loss_and_the_base_through_two() {
    let [a, _b, _c, d, e] = VOTERS;
    let mut cluster =
        super::super::cluster::Ensemble::start("fastpath-live-availability-five", FIVE_STATIC_VOTERS, super::super::codec::script::Shell::Admitted);
    let elected = cluster.elect(a);
    assert!(!elected.shell.is_every_replica_required, "five replicas tolerate a fast-path loss");
    cluster.set(a, super::super::codec::script::Switch::FastFirst, true);
    let whole = Put::new("five-whole", PutKey("k1"));
    assert!(cluster.put(a, &whole).is_before_base_commit, "fast with every replica up");
    cluster.settle(a);

    cluster.crash(e);
    let one_down = Put::new("five-one-down", PutKey("k2"));
    assert!(cluster.put(a, &one_down).is_before_base_commit, "four acknowledgements still commit fast");
    cluster.settle(a);

    cluster.set(a, super::super::codec::script::Switch::FastFirst, false);
    cluster.crash(d);
    let two_down = Put::new("five-two-down", PutKey("k3"));
    let reply = cluster.put(a, &two_down);
    assert_eq!(reply.outcome, "committed", "the base majority of three keeps committing");
    assert!(!reply.is_before_base_commit, "three acknowledgements miss the superquorum");
    let settled = cluster.settle(a);
    assert_eq!(settled.len(), 3);
    assert_eq!(settled[a].shell.counters.fast_commits, 2);
    super::steps::assert_converged(&settled, &super::steps::refs(&[&whole, &one_down, &two_down]));
    super::steps::assert_shells_healthy(&cluster.stop());
}
