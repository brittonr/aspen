//! A signed write executes only on the leader of the term it is fenced to, and every admitting host
//! records its nonce durably before any effect.

const FENCED: &str = "fenced to Raft term";
/// The replay marker is created exclusively, so a replayed nonce meets an existing marker file.
const RECORDED: &str = "exists";

// r[verify molten.consensus.reliability_replay_and_failstop]
#[test]
fn signed_write_replays_are_denied_after_failover_and_restart_while_resigned_retries_commit() {
    let mut cluster = super::hosts::Cluster::start("replay", Default::default()).expect("three reliability hosts");
    // The term leader executes a write fenced to its term; the same signed write replayed to it in
    // that term meets its durable marker.
    let first = cluster.expect(cluster.leader_write(super::cohort::VALUES[1]), "the term leader commits");
    let (leader, term, write) = (first.leader.as_str(), first.term, &first.write);
    let leader_endpoint = cluster.endpoint(leader);
    let replay = super::client::definitive(write, leader_endpoint, super::hosts::CONVERGENCE);
    assert_nonce_recorded(&replay, "same-term replay");

    // Failover: the leader stops, the survivors elect a later term and commit a re-signed retry.
    let teardown = cluster.expect(cluster.client.teardown(leader_endpoint), "sign teardown");
    assert_eq!(
        super::client::send(&teardown, leader_endpoint).outcome,
        crate::live_reliability::protocol::Outcome::Ok
    );
    let exit = cluster.exit(leader);
    assert!(exit.is_stopped(), "the leader stops: {exit:?}");
    let survivors = super::cohort::NODES.into_iter().filter(|node_id| *node_id != leader).collect::<Vec<_>>();
    let failover = cluster.expect(
        cluster.leader_via(survivors[0], super::cohort::VALUES[1], &survivors[1..]),
        "re-signed retry commits after failover",
    );
    assert!(failover.term > term, "failover leads a later term than {term}: {}", failover.term);

    // The pre-failover write, replayed to the new leader, which never saw its nonce, meets the fence.
    let replay = super::client::send(write, cluster.endpoint(&failover.leader));
    assert!(super::client::is_denied_by(&replay, FENCED), "failover replay: {replay:?}");

    // Restart: the stopped leader's node root keeps its marker across the new host process.
    let relaunched = cluster.launch(leader);
    cluster.expect(relaunched, "restart the stopped leader");
    let rejoined = cluster.client.answered_read(leader_endpoint, leader_endpoint, super::hosts::CONVERGENCE);
    cluster.expect(rejoined.map(drop), "restarted host serves");
    let replay = super::client::definitive(write, leader_endpoint, super::hosts::CONVERGENCE);
    assert_nonce_recorded(&replay, "replay after restart");

    // A legitimate retry is re-signed for the current term with a fresh nonce and commits.
    let retry = cluster.client.committed_write(leader_endpoint, super::cohort::VALUES[0], super::hosts::CONVERGENCE);
    let (_retry, retry_term) = cluster.expect(retry, "re-signed retry through the restarted host");
    assert!(retry_term >= failover.term);
}

/// A replay denied at admission by an existing durable nonce marker, before the term fence.
fn assert_nonce_recorded(response: &crate::live_reliability::protocol::Response, attempt: &str) {
    assert!(super::client::is_denied_by(response, RECORDED), "{attempt}: {response:?}");
    assert!(!super::client::is_denied_by(response, FENCED), "{attempt} is denied by its nonce: {response:?}");
}
