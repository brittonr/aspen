//! A signed write executes only on the leader of the term it is fenced to, and every admitting host
//! records its nonce durably before any effect.

const FENCED: &str = "fenced to Raft term";
/// The replay marker is created exclusively, so a replayed nonce meets an existing marker file.
const RECORDED: &str = "exists";
/// Writes the term leader executes before failover, one replay attempt each after failover: a
/// replay that meets an election in progress is answered uncertain after its host recorded the
/// nonce, so it cannot be resent.
const PRE_FAILOVER_WRITES: usize = 4;

// r[verify molten.consensus.reliability_replay_and_failstop]
#[test]
fn signed_write_replays_are_denied_after_failover_and_restart_while_resigned_retries_commit() {
    let mut cluster =
        super::super::support::hosts::Cluster::start("replay", Default::default()).expect("three reliability hosts");
    // The term leader executes writes fenced to its term; the same signed write replayed to it in
    // that term meets its durable marker.
    let first =
        cluster.expect(cluster.leader_write(super::super::support::cohort::VALUES[1]), "the term leader commits");
    let (leader, term, write) = (first.leader.as_str(), first.term, &first.write);
    let leader_endpoint = cluster.endpoint(leader);
    let executed = executed_in_term(&cluster, &first);
    let replay =
        super::super::support::client::definitive(write, leader_endpoint, super::super::support::hosts::CONVERGENCE);
    assert_nonce_recorded(&replay, "same-term replay");

    // Failover: the leader stops, the survivors elect a later term and commit a re-signed retry.
    let teardown = cluster.expect(cluster.client.teardown(leader_endpoint), "sign teardown");
    assert_eq!(
        super::super::support::client::send(&teardown, leader_endpoint).outcome,
        crate::live_reliability::protocol::Outcome::Ok
    );
    let exit = cluster.exit(leader);
    assert!(exit.is_stopped(), "the leader stops: {exit:?}");
    let survivors = super::super::support::cohort::NODES
        .into_iter()
        .filter(|node_id| *node_id != leader)
        .collect::<Vec<_>>();
    let failover = cluster.expect(
        cluster.leader_via(survivors[0], super::super::support::cohort::VALUES[1], &survivors[1..]),
        "re-signed retry commits after failover",
    );
    assert!(failover.term > term, "failover leads a later term than {term}: {}", failover.term);

    // A pre-failover write, replayed through the new leader, which never saw its nonce, meets the
    // fence; no replay is accepted or denied otherwise.
    let attempts = attempt_until_judged(&cluster, &executed, cluster.endpoint(&failover.leader));
    let judged = attempts.last().expect("at least one failover replay");
    assert!(super::super::support::client::is_denied_by(judged, FENCED), "failover replay: {attempts:?}");

    // Restart: the stopped leader's node root keeps its marker across the new host process.
    let relaunched = cluster.launch(leader);
    cluster.expect(relaunched, "restart the stopped leader");
    let rejoined =
        cluster
            .client
            .answered_read(leader_endpoint, leader_endpoint, super::super::support::hosts::CONVERGENCE);
    cluster.expect(rejoined.map(drop), "restarted host serves");
    let replay =
        super::super::support::client::definitive(write, leader_endpoint, super::super::support::hosts::CONVERGENCE);
    assert_nonce_recorded(&replay, "replay after restart");

    // A legitimate retry is re-signed for the current term with a fresh nonce and commits.
    let retry = cluster.client.committed_write(
        leader_endpoint,
        super::super::support::cohort::VALUES[0],
        super::super::support::hosts::CONVERGENCE,
    );
    let (_retry, retry_term) = cluster.expect(retry, "re-signed retry through the restarted host");
    assert!(retry_term >= failover.term);
}

/// The term leader's first write and up to [`PRE_FAILOVER_WRITES`] in all that it commits in the
/// same term. Each is sent to the leader alone, so no other host holds its nonce. A write that
/// does not commit (leadership moved) ends the series, since later ones would be fenced too.
fn executed_in_term(
    cluster: &super::super::support::hosts::Cluster,
    first: &super::super::support::hosts::Leadership,
) -> Vec<crate::live_reliability::protocol::Request> {
    let endpoint = cluster.endpoint(&first.leader);
    let mut executed = vec![first.write.clone()];
    while executed.len() < PRE_FAILOVER_WRITES {
        let write = cluster.client.write(endpoint, super::super::support::cohort::VALUES[1], first.term);
        let write = cluster.expect(write, "sign a write fenced to the leader term");
        if super::super::support::client::send(&write, endpoint).outcome
            != crate::live_reliability::protocol::Outcome::Ok
        {
            break;
        }
        executed.push(write);
    }
    executed
}

/// Replay `executed` writes to `target` in turn until a leader judges one. Each attempt first waits
/// until `target` answers a linearizable read, so a leader is observed through it. An election can
/// still start before the replay arrives; `target` then answers pre-effect uncertainty after it has
/// durably recorded the nonce, or a routing denial (`leader-not-observed`, `leader-not-current`,
/// `leader-unreachable`) that no leader judged, so the next attempt replays the next write instead
/// of resending it.
fn attempt_until_judged(
    cluster: &super::super::support::hosts::Cluster,
    executed: &[crate::live_reliability::protocol::Request],
    target: std::net::SocketAddr,
) -> Vec<crate::live_reliability::protocol::Response> {
    let mut attempts = Vec::with_capacity(executed.len());
    for write in executed {
        let observed = cluster.client.answered_read(target, target, super::super::support::hosts::CONVERGENCE);
        cluster.expect(observed.map(drop), "a leader is observed through the failover leader");
        let response = super::super::support::client::send(write, target);
        let is_judged = response.outcome != crate::live_reliability::protocol::Outcome::Info
            && !crate::live_reliability::protocol::is_routing_denial(&response);
        attempts.push(response);
        if is_judged {
            break;
        }
    }
    attempts
}

/// A replay denied at admission by an existing durable nonce marker, before the term fence.
fn assert_nonce_recorded(response: &crate::live_reliability::protocol::Response, attempt: &str) {
    assert!(super::super::support::client::is_denied_by(response, RECORDED), "{attempt}: {response:?}");
    assert!(
        !super::super::support::client::is_denied_by(response, FENCED),
        "{attempt} is denied by its nonce: {response:?}"
    );
}
