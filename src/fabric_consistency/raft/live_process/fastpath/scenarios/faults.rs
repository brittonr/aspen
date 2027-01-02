//! Faults across three processes. A minority partition: the isolated follower drops every base
//! event and fast-path frame, so the fast path cannot commit and the original path commits with
//! the majority; after the heal the follower's base log catches up, while its acceptance order
//! for the view stays divergent and keeps refusing fast commits until the next view change
//! restores them. A proposer crash after a fast reply: the followers hold the command only in
//! their fast-acceptance tables, the new leader recovers it through the base log before its
//! recovery marker, and holds a client submission of the new term until after that marker.

use super::super::*;

type Put = super::super::codec::script::Put;

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_processes_partition_a_minority_and_heal_it() {
    let [a, b, c] = [VOTERS[0], VOTERS[1], VOTERS[2]];
    let mut cluster =
        super::super::cluster::Ensemble::start("fastpath-live-partition", THREE_STATIC_VOTERS, super::super::codec::script::Shell::Admitted);
    cluster.elect(a);
    cluster.set(a, super::super::codec::script::Switch::FastFirst, true);
    let before = Put::new("partition-before", PutKey("k1"));
    assert!(cluster.put(a, &before).is_before_base_commit, "fast with every replica reachable");
    let settled = cluster.settle(a);

    cluster.set(a, super::super::codec::script::Switch::FastFirst, false);
    cluster.set(c, super::super::codec::script::Switch::Isolate, true);
    let isolated = Put::new("partition-isolated", PutKey("k2"));
    let reply = cluster.put(a, &isolated);
    assert_eq!(reply.outcome, "committed", "the majority commits on the original path");
    assert!(!reply.is_before_base_commit, "no fast commit without the isolated replica");
    let minority = cluster.wait(c, WaitGoal("the isolated Accept dropped"), |state| {
        state.wire.dropped > settled[c].wire.dropped
    });
    assert!(!minority.commands().contains(&isolated.request_ref()), "the isolated replica learned nothing");
    assert!(!minority.shell.accepted.contains(&isolated.request_ref()));

    cluster.set(c, super::super::codec::script::Switch::Isolate, false);
    cluster.wait(c, WaitGoal("the healed base log"), |state| state.commands().contains(&isolated.request_ref()));
    cluster.set(a, super::super::codec::script::Switch::FastFirst, true);
    let divergent = Put::new("partition-divergent", PutKey("k3"));
    let reply = cluster.put(a, &divergent);
    assert_eq!(reply.outcome, "committed");
    assert!(!reply.is_before_base_commit, "a divergent acceptance order refuses the fast commit");
    let settled = cluster.settle(a);
    assert_eq!(settled[a].shell.counters.fast_commits, 1);

    let reelected = cluster.elect(b);
    assert!(reelected.term > settled[a].term, "the heal's view change is a new term");
    cluster.set(b, super::super::codec::script::Switch::FastFirst, true);
    let after = Put::new("partition-after", PutKey("k4"));
    assert!(cluster.put(b, &after).is_before_base_commit, "the next view restores the fast path");
    let settled = cluster.settle(b);
    super::steps::assert_converged(&settled, &super::steps::refs(&[&before, &isolated, &divergent, &after]));
    for (node_id, state) in &settled {
        assert_eq!(state.markers().len(), 2, "{node_id} committed one marker per view");
    }
    super::steps::assert_shells_healthy(&cluster.stop());
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_processes_recover_a_fast_commit_after_the_proposer_crashes() {
    let [a, b, c] = [VOTERS[0], VOTERS[1], VOTERS[2]];
    let mut cluster =
        super::super::cluster::Ensemble::start("fastpath-live-proposer-crash", THREE_STATIC_VOTERS, super::super::codec::script::Shell::Admitted);
    cluster.elect(a);
    cluster.settle(a);
    for follower in [b, c] {
        cluster.set(follower, super::super::codec::script::Switch::HoldEntries, true);
    }
    let fast = Put::new("crash-fast", PutKey("k1"));
    let reply = cluster.put(a, &fast);
    assert_eq!(reply.outcome, "committed");
    assert!(reply.is_before_base_commit, "the proposer answered from the fast path");
    for follower in [b, c] {
        let state = cluster.wait(follower, WaitGoal("the fast acceptance"), |state| {
            state.shell.accepted.contains(&fast.request_ref())
        });
        assert!(state.log.iter().all(|entry| entry.request_ref != fast.request_ref()), "{follower} base log lacks it");
    }
    cluster.crash(a);

    for follower in [b, c] {
        cluster.set(follower, super::super::codec::script::Switch::HoldEntries, false);
    }
    let held = Put::new("crash-held", PutKey("k2"));
    cluster.submit(b, std::slice::from_ref(&held), super::super::codec::script::When::Recovering);
    let leader = cluster.elect(b);
    assert_eq!(cluster.answer(b, &held).outcome, "committed");
    let settled = cluster.settle(b);
    super::steps::assert_converged(&settled, &super::steps::refs(&[&fast, &held]));
    for (node_id, state) in &settled {
        let marker = state.markers().into_iter().find(|marker| marker.term == leader.term).expect("new-view marker");
        let recovered = state.index_of(&fast.request_ref()).expect("recovered fast commit");
        let new_work = state.index_of(&held.request_ref()).expect("new-view work");
        assert!(recovered < marker.index, "{node_id}: the recovered command precedes the marker");
        assert!(new_work > marker.index, "{node_id}: no new-view work before the marker");
    }
    let counters = settled[b].shell.counters;
    assert!(counters.held >= 1, "the new leader held the submission during recovery");
    assert!(counters.recovered >= 1, "the new leader recovered the fast commit");
    super::steps::assert_shells_healthy(&cluster.stop());
}
