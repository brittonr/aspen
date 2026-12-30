//! Two of three recipe-configured hosts elect a leader and commit while the third voter is down.
//! Every host starts empty, so the cohort first elects and commits with all three up (an empty
//! start rebuilds, and a fresh cohort elects only once every member has reported); then the first
//! voter stops. The down voter sorts first, so every Raft step of the survivors dials it before the
//! live voter from the same fixed client address: that send returns within the transport timeout
//! and frees the address instead of holding the host for Iroh's endpoint close drain.

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[test]
fn two_recipe_hosts_elect_and_commit_while_the_first_voter_is_down() {
    let mut cluster =
        super::super::support::hosts::Cluster::start("one-voter-down", Default::default()).expect("three hosts");
    let [a, b, c] = super::super::support::cohort::NODES;
    let settled = cluster.settled(|cluster| cluster.leader_write(super::super::support::cohort::VALUES[1]));
    cluster.expect(settled, "the full cohort elects and commits once");
    let teardown = cluster.expect(cluster.client.teardown(cluster.endpoint(a)), "sign teardown");
    let stopped = super::super::support::client::send(&teardown, cluster.endpoint(a));
    assert_eq!(stopped.outcome, crate::live_reliability::protocol::Outcome::Ok, "{stopped:?}");
    let exit = cluster.exit(a);
    assert!(exit.is_stopped(), "the first voter stops: {exit:?}");
    let first =
        cluster.expect(cluster.leader_via(b, super::super::support::cohort::VALUES[0], &[c]), "elect and commit");
    assert_ne!(first.leader, a, "the down voter cannot lead");
    for node_id in [b, c] {
        let read = cluster.client.answered_read(
            cluster.endpoint(node_id),
            cluster.endpoint(node_id),
            super::super::support::hosts::CONVERGENCE,
        );
        cluster.expect(read.map(drop), "read through a live voter");
        assert!(cluster.is_running(node_id), "{node_id} keeps serving");
    }
    assert!(!cluster.is_running(a), "the first voter stays down");
}

#[test]
fn the_recipe_derives_a_peer_timeout_below_the_election_timeout_and_admission_denies_one_that_is_not() {
    let material = super::super::support::cohort::materialize(Default::default()).expect("recipe cohort");
    for node in &material.nodes {
        let configuration: super::super::super::Configuration =
            serde_json::from_value(node.grant.configuration.clone()).expect("signed configuration");
        let election_ms = configuration.replica.election_min_ticks * configuration.time.tick_ms;
        assert_eq!(configuration.transport.timeout_ms, election_ms / 2, "half the minimum election timeout");
        super::super::super::setup::decoder::admit_failover(&configuration).expect("derived timeout admitted");

        let mut stalled = configuration;
        stalled.transport.timeout_ms = election_ms;
        let denied =
            super::super::super::setup::decoder::admit_failover(&stalled).expect_err("timeout at the election timeout");
        assert!(
            denied
                .to_string()
                .contains(super::super::super::setup::decoder::TRANSPORT_TIMEOUT_NOT_BELOW_ELECTION),
            "{denied}"
        );
    }
}

/// The recipe's timeout leaves a skipped follower's redial, dial and heartbeat (10 + 2.5 + 5
/// ticks) below its 20-tick election minimum; a heartbeat of 7 ticks still fits, one of 8 does not.
// r[verify molten.consensus.raft_unreachable_peer_send_bound]
#[test]
fn admission_denies_a_redial_dial_and_heartbeat_that_reach_the_election_timeout() {
    let material = super::super::support::cohort::materialize(Default::default()).expect("recipe cohort");
    for node in &material.nodes {
        let parse = || -> super::super::super::Configuration {
            serde_json::from_value(node.grant.configuration.clone()).expect("signed configuration")
        };
        let mut fitting = parse();
        fitting.replica.heartbeat_ticks = 7;
        super::super::super::setup::decoder::admit_failover(&fitting).expect("19.5 of 20 ticks admitted");

        let mut silent = parse();
        silent.replica.heartbeat_ticks = 8;
        let denied = super::super::super::setup::decoder::admit_failover(&silent).expect_err("20.5 of 20 ticks");
        assert!(
            denied.to_string().contains(super::super::super::setup::decoder::REDIAL_NOT_BELOW_ELECTION),
            "{denied}"
        );
    }
}
