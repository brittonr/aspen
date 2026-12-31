//! A `Failed` replica outcome latches fail-stop on the host that observed it; plain denials do not.

#![cfg(test)]

const QUARANTINED: &str = "replica quarantined";
const FENCED: &str = "fenced to Raft term";
/// Node A's durable log holds its startup, its election and a few writes, then a durable append
/// fails: a real effect failure inside a public operation.
const FILLING_LOG_RECORDS: u64 = 64;
/// B and C tick ten times slower than A, so A wins the first election and they stay followers.
const FOLLOWER_TICK_MS: u64 = 1_000;
const MAX_WRITES: usize = 128;
const ACTIVE_FILE: &str = "coordination-active.json";

// r[verify molten.consensus.reliability_replay_and_failstop]
#[test]
fn a_quarantined_leader_answers_uncertainty_and_fail_stops_while_plain_denials_keep_it_serving() {
    let leader = super::super::support::cohort::Tuning {
        max_log_records: Some(FILLING_LOG_RECORDS),
        ..Default::default()
    };
    let follower = super::super::support::cohort::Tuning {
        tick_ms: FOLLOWER_TICK_MS,
        max_log_records: None,
    };
    let mut cluster = super::super::support::hosts::Cluster::start("failstop", [leader, follower, follower])
        .expect("three reliability hosts");
    let [a, b, c] = super::super::support::cohort::NODES;
    // The hosts start empty: the first commit counts once every member's rebuild is done.
    let first = cluster.settled(|cluster| cluster.leader_via(b, super::super::support::cohort::VALUES[0], &[a, c]));
    let first = cluster.expect(first, "first leader");
    assert_eq!(first.leader, a, "node A, with the fastest timers, leads");
    let endpoint = cluster.endpoint(a);

    // Plain denials answer their operation and latch nothing.
    let stale = cluster.expect(
        cluster.client.write(endpoint, super::super::support::cohort::VALUES[1], first.term + 1),
        "sign write",
    );
    let denied = super::super::support::client::send(&stale, endpoint);
    assert!(super::super::support::client::is_denied_by(&denied, FENCED), "{denied:?}");
    let replayed =
        super::super::support::client::definitive(&first.write, endpoint, super::super::support::hosts::EXIT);
    assert_eq!(replayed.outcome, crate::live_reliability::protocol::Outcome::Fail, "{replayed:?}");
    assert!(cluster.is_running(a), "plain denials keep node A serving");

    // Node A's durable log fills inside a public write: the client hears an uncertain outcome.
    let quarantine = fill_until_quarantined(&cluster, endpoint, first.term);
    assert_eq!(quarantine.outcome, crate::live_reliability::protocol::Outcome::Info, "{quarantine:?}");
    let diagnostic = quarantine.diagnostic.clone().unwrap_or_default();
    assert!(diagnostic.contains(QUARANTINED), "{quarantine:?}");

    // The host fail-stops right after that answer and serves nothing more.
    assert_eq!(cluster.client.term(endpoint), None, "a quarantined host answers no probe");
    let after = cluster
        .expect(cluster.client.write(endpoint, super::super::support::cohort::VALUES[0], first.term), "sign write");
    let refused = super::super::support::client::send(&after, endpoint);
    assert_ne!(refused.outcome, crate::live_reliability::protocol::Outcome::Ok, "{refused:?}");
    let exit = cluster.exit(a);
    assert!(!exit.success, "node A exits fail-stop: {exit:?}");
    assert_eq!(cluster.expect(active_state(&cluster, a), "node A control state"), "failed");
    for follower in [b, c] {
        assert!(cluster.is_running(follower), "{follower} saw no failed effect and keeps running");
    }
}

/// Write through the leader until one write is not answered `Ok`.
fn fill_until_quarantined(
    cluster: &super::super::support::hosts::Cluster,
    endpoint: std::net::SocketAddr,
    term: u64,
) -> crate::live_reliability::protocol::Response {
    for value in super::super::support::cohort::VALUES.into_iter().cycle().take(MAX_WRITES) {
        let write = cluster.expect(cluster.client.write(endpoint, value, term), "sign write");
        let response = super::super::support::client::send(&write, endpoint);
        if response.outcome != crate::live_reliability::protocol::Outcome::Ok {
            return response;
        }
    }
    panic!("node A's durable log never filled within {MAX_WRITES} writes\n{}", cluster.logs())
}

/// The lifecycle state the host last published under its node root.
fn active_state(cluster: &super::super::support::hosts::Cluster, node_id: &str) -> crate::failures::Result<String> {
    let bytes = cluster.root(node_id)?.read(&crate::node_state::RelativePath::parse(ACTIVE_FILE)?, 65_536)?;
    let active: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| super::super::support::cohort::invalid(error.to_string()))?;
    Ok(active["state"].as_str().unwrap_or_default().to_string())
}

#[test]
fn rebinding_a_node_capacity_rederives_every_identity_the_recipe_binds_to_it() {
    let material = super::super::support::cohort::materialize(Default::default()).expect("recipe cohort");
    for node in &material.nodes {
        let configuration: super::super::super::Configuration =
            serde_json::from_value(node.grant.configuration.clone()).expect("signed configuration");
        let mut same = configuration.clone();
        let records = configuration.durability.profile.max_log_records;
        super::super::super::recipe::node::rebind_durable_log_records(&mut same, records).expect("same capacity");
        assert_eq!(serde_json::to_value(&same).ok(), serde_json::to_value(&configuration).ok());

        let mut smaller = configuration.clone();
        super::super::super::recipe::node::rebind_durable_log_records(&mut smaller, FILLING_LOG_RECORDS)
            .expect("smaller");
        assert_ne!(smaller.durability.profile.profile_ref, configuration.durability.profile.profile_ref);
        assert_ne!(smaller.replica.durable_log_ref, configuration.replica.durable_log_ref);
        assert_ne!(smaller.replica.profile_ref, configuration.replica.profile_ref);
        let profile = smaller.durability.profile.clone().into_profile().expect("admitted durable profile");
        smaller.durability.namespace.clone().into_descriptor(&profile).expect("admitted namespace binding");
    }
}
