//! Two of three recipe-configured hosts elect a leader and commit while the third voter is down.
//! The down voter sorts first, so every Raft step of the survivors dials it before the live voter
//! from the same fixed client address: that send returns within the transport timeout and frees the
//! address instead of holding the host for Iroh's endpoint close drain.

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[test]
fn two_recipe_hosts_elect_and_commit_while_the_first_voter_is_down() {
    let mut cluster = super::cluster::Cluster::provisioned("one-voter-down", Default::default()).expect("node roots");
    let [a, b, c] = super::cohort::NODES;
    for node_id in [b, c] {
        let launched = cluster.launch(node_id);
        cluster.expect(launched, "start a live voter");
    }
    let first = cluster.expect(cluster.leader_via(b, super::cohort::VALUES[0], &[c]), "elect and commit");
    assert_ne!(first.leader, a, "the down voter cannot lead");
    for node_id in [b, c] {
        let read = cluster.client.answered_read(
            cluster.endpoint(node_id),
            cluster.endpoint(node_id),
            super::cluster::CONVERGENCE,
        );
        cluster.expect(read.map(drop), "read through a live voter");
        assert!(cluster.is_running(node_id), "{node_id} keeps serving");
    }
    assert!(!cluster.is_running(a), "the first voter stays down");
}

#[test]
fn the_recipe_derives_a_peer_timeout_below_the_election_timeout_and_admission_denies_one_that_is_not() {
    let material = super::cohort::materialize(Default::default()).expect("recipe cohort");
    for node in &material.nodes {
        let configuration: super::super::Configuration =
            serde_json::from_value(node.grant.configuration.clone()).expect("signed configuration");
        let election_ms = configuration.replica.election_min_ticks * configuration.time.tick_ms;
        assert_eq!(configuration.transport.timeout_ms, election_ms / 2, "half the minimum election timeout");
        super::super::decoder::admit_failover(&configuration).expect("derived timeout admitted");

        let mut stalled = configuration;
        stalled.transport.timeout_ms = election_ms;
        let denied = super::super::decoder::admit_failover(&stalled).expect_err("timeout at the election timeout");
        assert!(denied.to_string().contains(super::super::decoder::TRANSPORT_TIMEOUT_NOT_BELOW_ELECTION), "{denied}");
    }
}
