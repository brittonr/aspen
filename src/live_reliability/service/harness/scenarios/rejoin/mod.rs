//! A follower that stops and restarts while the leader keeps its quorum raises no term. Node C
//! ticks every 10 ms, so its election timer fires 200–400 ms after each of node A's heartbeats,
//! which come every 500 ms: before every heartbeat reaches it. Before pre-vote each of those
//! timeouts started an election in a new term, and node A stepped down for it. With pre-vote node
//! A, which holds quorum contact, and node B, which keeps hearing node A, refuse node C's
//! pre-votes, so node A keeps leading its term. Every host starts empty and a member that joins
//! with an empty Raft namespace rebuilds and fences above the leader's term by design, so the
//! cohort first commits with all three up, whoever leads it. Node C then stops, and node B
//! restarts with no leader contact, so node A, the faster of the two, leads; node C then rejoins
//! and restarts from its durable state.

/// Node B's Raft tick: its elections take 10–20 s, so it keeps following node A.
const FOLLOWER_TICK_MS: u64 = 500;
/// Node C's Raft tick: elections after 200–400 ms, shorter than node A's 500 ms heartbeat period.
const REJOINER_TICK_MS: u64 = 10;
/// How long node C runs before the terms are compared: at least a dozen of its election timeouts.
const REJOINED: std::time::Duration = std::time::Duration::from_secs(5);

// r[verify molten.consensus.raft_pre_vote]
// r[verify molten.consensus.raft_leader_stickiness]
#[test]
fn a_follower_restarting_while_the_leader_keeps_its_quorum_raises_no_term() {
    let [a, b, c] = super::super::support::cohort::NODES;
    let slow = super::super::support::cohort::Tuning {
        tick_ms: FOLLOWER_TICK_MS,
        ..Default::default()
    };
    let eager = super::super::support::cohort::Tuning {
        tick_ms: REJOINER_TICK_MS,
        ..Default::default()
    };
    let mut cluster =
        super::super::support::hosts::Cluster::provisioned("pre-vote-rejoin", [Default::default(), slow, eager])
            .expect("three roots");
    for node in [a, b, c] {
        let launched = cluster.launch(node);
        cluster.expect(launched, "start a host");
    }
    let settled = cluster.settled(|cluster| cluster.leader_write(super::super::support::cohort::VALUES[0]));
    cluster.expect(settled, "the full cohort elects and commits once");
    for node in [c, b] {
        stop(&mut cluster, node);
    }
    let relaunched = cluster.launch(b);
    cluster.expect(relaunched, "restart node B");
    let first =
        cluster.expect(cluster.leader_write(super::super::support::cohort::VALUES[1]), "node A leads and commits");
    assert_eq!(first.leader, a, "the faster of the two running voters leads");

    for start in ["rejoins", "restarts"] {
        if start == "restarts" {
            stop(&mut cluster, c);
        }
        let launched = cluster.launch(c);
        cluster.expect(launched, "start node C");
        let answered = super::super::support::client::eventually(
            super::super::support::hosts::CONVERGENCE,
            "node C answers a probe",
            || cluster.client.term(cluster.endpoint(c)),
        );
        cluster.expect(answered, "node C serves");
        std::thread::sleep(REJOINED);
        for node in [a, b, c] {
            let term = cluster.client.term(cluster.endpoint(node));
            assert_eq!(
                term,
                Some(first.term),
                "{node} keeps term {} after node C {start}\n{}",
                first.term,
                cluster.logs()
            );
        }
        let leader = cluster.endpoint(a);
        let write = cluster
            .expect(cluster.client.write(leader, super::super::support::cohort::VALUES[0], first.term), "sign write");
        let committed = super::super::support::client::send(&write, leader);
        assert_eq!(
            committed.outcome,
            crate::live_reliability::protocol::Outcome::Ok,
            "node A still commits in its term after node C {start}: {committed:?}"
        );
    }
}

fn stop(cluster: &mut super::super::support::hosts::Cluster, node_id: &str) {
    let endpoint = cluster.endpoint(node_id);
    let teardown = cluster.expect(cluster.client.teardown(endpoint), "sign teardown");
    let stopped = super::super::support::client::send(&teardown, endpoint);
    assert_eq!(stopped.outcome, crate::live_reliability::protocol::Outcome::Ok, "{stopped:?}");
    let exit = cluster.exit(node_id);
    assert!(exit.is_stopped(), "{node_id} stops: {exit:?}");
}
