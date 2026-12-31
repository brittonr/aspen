//! A leader left alone by a majority stop keeps its term but takes no work it cannot complete. Held
//! for many election timeouts under client load, every operation sent to it ends well inside its
//! deadline with a definite outcome, apart from writes it accepted before it noticed; once both
//! followers restart, recovery through it answers ready in its term. Before the leader tracked
//! quorum contact it accepted every write and read and answered none, so each waited out its 10 s
//! deadline uncertain while the host served one operation at a time, and the backlog stretched a
//! short planned outage tenfold.

#![cfg(test)]

/// The followers' Raft tick: their elections take 10–20 s, so node A leads, and after their
/// restart they rejoin its term from its heartbeats instead of electing.
const FOLLOWER_TICK_MS: u64 = 500;
/// The outage: six of node A's minimum election timeouts (2 s at its 100 ms tick).
const OUTAGE: std::time::Duration = std::time::Duration::from_secs(12);
/// Node A stops taking work one election timeout and at most one heartbeat after a quorum last
/// answered (2.5 s at its tick); three election timeouts cover a loaded host's late timers.
const DETECTED: std::time::Duration = std::time::Duration::from_secs(6);
/// Each operation's bound once node A has noticed (or from when it was sent, if later): half the
/// 10 s request deadline. The unfixed leader answered none before the deadline.
const PER_OPERATION: std::time::Duration = std::time::Duration::from_secs(5);
/// Concurrent clients, as in the production cohort's register workload.
const CLIENTS: usize = 4;
/// Each client's pause between operations.
const PACE: std::time::Duration = std::time::Duration::from_millis(250);
/// The write fence's denial of a write signed for another Raft term.
const FENCED: &str = "fenced to Raft term";

/// One operation sent during the outage: when it was sent, how long its answer took, and the
/// answer.
struct Sent {
    at: std::time::Duration,
    latency: std::time::Duration,
    is_write: bool,
    response: crate::live_reliability::protocol::Response,
}

// r[verify molten.consensus.reliability_leader_quorum_fail_fast]
// r[verify molten.consensus.raft_leader_quorum_contact]
#[test]
fn a_leader_left_without_a_quorum_refuses_work_at_once_and_recovers_when_its_followers_return() {
    let [a, b, c] = super::super::support::cohort::NODES;
    let slow = super::super::support::cohort::Tuning {
        tick_ms: FOLLOWER_TICK_MS,
        ..Default::default()
    };
    let mut cluster = super::super::support::hosts::Cluster::start("leader-survivor", [Default::default(), slow, slow])
        .expect("three reliability hosts");
    // The hosts start empty: the first commit counts once every member's rebuild is done.
    let first = cluster.settled(|cluster| cluster.leader_write(super::super::support::cohort::VALUES[1]));
    let first = cluster.expect(first, "node A leads and commits");
    assert_eq!(first.leader, a, "the fast-ticking voter leads");
    let leader = cluster.endpoint(a);
    let batches = cluster.expect(signed_batches(&cluster.client, leader, first.term), "sign the outage load");
    // A replayed write fenced to a later term: the write fence must judge it before the cut-off
    // check, or a stale replay would count as fenced without the fence running.
    let stale =
        cluster.expect(cluster.client.write(leader, super::super::support::cohort::VALUES[0], first.term + 1), "sign");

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
    let sent = load(leader, batches);
    let fenced = super::super::support::client::send(&stale, leader);
    assert_fail_fast(&sent, &fenced);

    for follower in [b, c] {
        let launched = cluster.launch(follower);
        cluster.expect(launched, "restart a follower");
    }
    let recovered = cluster.client.recovered(leader, super::super::support::hosts::CONVERGENCE);
    cluster.expect(recovered.map(drop), "recovery once the followers rejoin");
    let read = cluster.client.answered_read(leader, leader, super::super::support::hosts::CONVERGENCE);
    cluster.expect(read.map(drop), "a linearizable read once the followers rejoin");
    assert_eq!(
        cluster.client.term(leader),
        Some(first.term),
        "node A still leads the term it led before the outage"
    );
}

/// Each client's signed operations for the whole outage, alternating writes and reads, fenced to
/// node A's term. Signed up front: the session counts its operations and is not shared.
fn signed_batches(
    client: &super::super::support::client::Session,
    leader: std::net::SocketAddr,
    term: u64,
) -> crate::failures::Result<Vec<Vec<crate::live_reliability::protocol::Request>>> {
    let per_client = OUTAGE.as_millis().div_ceil(PACE.as_millis());
    (0..CLIENTS)
        .map(|_| {
            (0..per_client)
                .map(|operation| match operation % 2 {
                    0 => client.write(leader, super::super::support::cohort::VALUES[0], term),
                    _ => client.read(leader),
                })
                .collect()
        })
        .collect()
}

/// Every client sends its operations to node A, one at a time, until the outage ends.
fn load(leader: std::net::SocketAddr, batches: Vec<Vec<crate::live_reliability::protocol::Request>>) -> Vec<Sent> {
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        let clients = batches
            .into_iter()
            .map(|batch| scope.spawn(move || client_load(leader, start, batch)))
            .collect::<Vec<_>>();
        clients.into_iter().flat_map(|client| client.join().expect("client thread")).collect()
    })
}

fn client_load(
    leader: std::net::SocketAddr,
    start: std::time::Instant,
    batch: Vec<crate::live_reliability::protocol::Request>,
) -> Vec<Sent> {
    let mut sent = Vec::with_capacity(batch.len());
    for request in batch {
        let at = start.elapsed();
        if at >= OUTAGE {
            break;
        }
        let response = super::super::support::client::send(&request, leader);
        sent.push(Sent {
            at,
            latency: start.elapsed().saturating_sub(at),
            is_write: request.operation.as_ref().and_then(|operation| operation.get("function"))
                == Some(&serde_json::json!("write")),
            response,
        });
        std::thread::sleep(PACE);
    }
    sent
}

/// Node A notices within the detection bound, measured by its first refusal. From then on no
/// operation waits more than half its deadline: one sent earlier ends when node A notices, and
/// every later one is refused as retryable. No operation commits or reads without a quorum, and
/// only a write node A accepted before it noticed is uncertain. A stale-term write sent after
/// detection is denied by the write fence, not by the cut-off check.
fn assert_fail_fast(sent: &[Sent], fenced: &crate::live_reliability::protocol::Response) {
    let refusal = crate::live_reliability::protocol::LEADER_WITHOUT_QUORUM;
    let detected = sent
        .iter()
        .filter(|operation| super::super::support::client::is_denied_by(&operation.response, refusal))
        .map(|operation| operation.at + operation.latency)
        .min()
        .expect("node A refuses work once no quorum answers it");
    assert!(detected <= DETECTED, "node A noticed after {detected:?}");
    let refused_after = sent.iter().filter(|operation| operation.at >= detected).count();
    assert!(refused_after >= CLIENTS, "the load continued past detection: {} operations", sent.len());
    assert!(
        super::super::support::client::is_denied_by(fenced, FENCED),
        "the fence judges a stale write: {fenced:?}"
    );
    assert!(!super::super::support::client::is_denied_by(fenced, refusal), "the fence runs first: {fenced:?}");
    for operation in sent {
        let response = &operation.response;
        let summary = format!("sent at {:?}, answered in {:?}: {response:?}", operation.at, operation.latency);
        let answered = operation.at + operation.latency;
        assert!(answered <= operation.at.max(detected) + PER_OPERATION, "nothing waits past detection, {summary}");
        assert_ne!(response.outcome, crate::live_reliability::protocol::Outcome::Ok, "no quorum, {summary}");
        if response.outcome == crate::live_reliability::protocol::Outcome::Info {
            assert!(operation.is_write, "only a write is uncertain, {summary}");
            assert!(operation.at < detected, "only an early write is uncertain, {summary}");
        }
        if operation.at >= detected {
            assert!(super::super::support::client::is_denied_by(response, refusal), "refused, {summary}");
        }
    }
}
