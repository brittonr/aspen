//! A signed `Teardown` stops only the host whose endpoint it names.

const LOCAL_SCOPE: &str = "teardown-outside-local-endpoint";

// r[verify molten.consensus.reliability_replay_and_failstop]
#[test]
fn a_teardown_replayed_to_another_host_is_denied_while_its_named_host_stops_and_forwarding_continues() {
    let mut cluster =
        super::super::support::hosts::Cluster::start("teardown", Default::default()).expect("three reliability hosts");
    let [a, b, c] = super::super::support::cohort::NODES;
    cluster.expect(cluster.leader_via(a, super::super::support::cohort::VALUES[0], &[b, c]).map(drop), "first commit");
    assert_forwarding(&cluster, a);

    // Node B's own signed teardown, replayed to the other voters, is denied there and stops nothing.
    let teardown_b = cluster.expect(cluster.client.teardown(cluster.endpoint(b)), "sign teardown");
    for replayed_on in [a, c] {
        let response = super::super::support::client::definitive(
            &teardown_b,
            cluster.endpoint(replayed_on),
            super::super::support::hosts::EXIT,
        );
        assert!(
            super::super::support::client::is_denied_by(&response, LOCAL_SCOPE),
            "replayed to {replayed_on}: {response:?}"
        );
    }
    for node_id in super::super::support::cohort::NODES {
        assert!(cluster.is_running(node_id), "{node_id} kept serving");
    }
    assert_forwarding(&cluster, b);

    // The genuine local teardown stops node B, and only node B.
    let response = super::super::support::client::send(&teardown_b, cluster.endpoint(b));
    assert_eq!(response.outcome, crate::live_reliability::protocol::Outcome::Ok, "{response:?}");
    let exit = cluster.exit(b);
    assert!(exit.is_stopped(), "node B stops cleanly: {exit:?}");
    for survivor in [a, c] {
        assert!(cluster.is_running(survivor), "{survivor} kept serving");
    }
    let response =
        super::super::support::client::definitive(&teardown_b, cluster.endpoint(c), super::super::support::hosts::EXIT);
    assert!(
        super::super::support::client::is_denied_by(&response, LOCAL_SCOPE),
        "replayed after B stopped: {response:?}"
    );

    // Operations addressed to the stopped node are still admitted and forwarded by the survivors,
    // once a write commits in the survivors' term.
    let commit = cluster.client.committed_write(
        cluster.endpoint(a),
        super::super::support::cohort::VALUES[1],
        super::super::support::hosts::CONVERGENCE,
    );
    cluster.expect(commit.map(drop), "commit after teardown");
    for survivor in [a, c] {
        let forwarded = cluster.client.answered_read(
            cluster.endpoint(survivor),
            cluster.endpoint(b),
            super::super::support::hosts::CONVERGENCE,
        );
        cluster.expect(forwarded, "forwarded read after teardown");
    }
}

/// Every host answers a read addressed to `addressed`. At least two hosts are followers, so the
/// forwarding path to the leader is exercised.
fn assert_forwarding(cluster: &super::super::support::hosts::Cluster, addressed: &str) {
    for target in super::super::support::cohort::NODES {
        let forwarded = cluster.client.answered_read(
            cluster.endpoint(target),
            cluster.endpoint(addressed),
            super::super::support::hosts::CONVERGENCE,
        );
        cluster.expect(forwarded, "forwarded read");
    }
}
