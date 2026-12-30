//! A leader that stayed up while both other voters were down answers recovery again once they
//! rejoin its term. Its recovery during the outage started a quorum read whose probes went nowhere.
//! That read stayed pending at the leader until the term ended, and every later recovery reused its
//! ref and was refused as retryable, so the survivor of a majority stop never became ready again.

/// The followers' Raft tick: their elections take 10–20 s, so node A leads, and after their
/// restart they rejoin its term from its heartbeats (every 500 ms) instead of electing.
const FOLLOWER_TICK_MS: u64 = 500;
/// Deadline of the recovery sent during the outage: the leader starts its quorum read and gives
/// up on it well before the profile's recovery timeout.
const OUTAGE_RECOVERY_DEADLINE_MS: u64 = 2_000;

// r[verify molten.consensus.raft_pending_read_reprobe]
// r[verify molten.consensus.reliability_recovery_read_refs]
#[test]
fn a_surviving_leader_answers_recovery_once_the_restarted_followers_rejoin_its_term() {
    let [a, b, c] = super::super::support::cohort::NODES;
    let slow = super::super::support::cohort::Tuning {
        tick_ms: FOLLOWER_TICK_MS,
        ..Default::default()
    };
    let mut cluster = super::super::support::hosts::Cluster::start("recovery-reads", [Default::default(), slow, slow])
        .expect("three reliability hosts");
    // The hosts start empty: the first commit counts once every member's rebuild is done.
    let first = cluster.settled(|cluster| cluster.leader_write(super::super::support::cohort::VALUES[1]));
    let first = cluster.expect(first, "node A leads and commits");
    assert_eq!(first.leader, a, "the fast-ticking voter leads");
    let leader = cluster.endpoint(a);
    let before = cluster.client.recovered(leader, super::super::support::hosts::CONVERGENCE);
    cluster.expect(before.map(drop), "recovery with every voter up");

    for follower in [b, c] {
        let endpoint = cluster.endpoint(follower);
        let teardown = cluster.expect(cluster.client.teardown(endpoint), "sign teardown");
        assert_eq!(
            super::super::support::client::send(&teardown, endpoint).outcome,
            crate::live_reliability::protocol::Outcome::Ok
        );
        let exit = cluster.exit(follower);
        assert!(exit.is_stopped(), "{follower} stops: {exit:?}");
    }
    let outage = cluster.expect(cluster.client.recover(leader, OUTAGE_RECOVERY_DEADLINE_MS), "sign recovery");
    assert_ne!(
        super::super::support::client::send(&outage, leader).outcome,
        crate::live_reliability::protocol::Outcome::Ok,
        "a leader without a quorum cannot recover"
    );

    for follower in [b, c] {
        let launched = cluster.launch(follower);
        cluster.expect(launched, "restart a follower");
    }
    let after = cluster.client.recovered(leader, super::super::support::hosts::CONVERGENCE);
    cluster.expect(after.map(drop), "recovery once the followers rejoin");
    assert_eq!(
        cluster.client.term(leader),
        Some(first.term),
        "node A still leads the term it led before the outage"
    );
}
