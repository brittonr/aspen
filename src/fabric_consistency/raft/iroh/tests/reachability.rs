//! Send rounds over scripted peers on paused Tokio time: a stopped peer never completes its dial, a
//! slow peer is connected but takes most of the transport timeout to exchange a large frame, and a
//! live peer answers at once. The local bind can be made to fail.

use super::*;

const NODE_B: &str = super::tests::NODE_B;
const NODE_C: &str = super::tests::NODE_C;
const TRANSPORT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
/// A large frame's exchange: longer than the dial bound, shorter than the transport timeout.
const SLOW_EXCHANGE: std::time::Duration = std::time::Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Stopped,
    Slow,
    Live,
}

/// Scripted peers by id, whether the local bind fails, and every dial with the instant it started.
///
/// Lock ordering: `reach` and `dials` are acquired independently and never held simultaneously.
#[derive(Debug, Clone, Default)]
struct ScriptedLink {
    reach: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Reach>>>,
    is_bind_failing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    dials: std::sync::Arc<std::sync::Mutex<Vec<(String, tokio::time::Instant)>>>,
}

impl ScriptedLink {
    fn set(&self, peer: &str, reach: Reach) {
        self.reach.lock().expect("reach").insert(peer.to_owned(), reach);
    }

    fn fail_binds(&self, is_failing: bool) {
        self.is_bind_failing.store(is_failing, std::sync::atomic::Ordering::SeqCst);
    }

    fn dials_of(&self, peer: &str) -> usize {
        self.dials.lock().expect("dials").iter().filter(|(dialled, _)| dialled == peer).count()
    }

    fn first_dial_of(&self, peer: &str) -> tokio::time::Instant {
        let dials = self.dials.lock().expect("dials");
        dials.iter().find(|(dialled, _)| dialled == peer).map(|(_, started)| *started).expect("a dial")
    }
}

impl PeerLink for ScriptedLink {
    type Bound = Self;
    type Dialed = (Reach, String);
    type Peer = String;

    async fn bind(&self, _timeout: std::time::Duration) -> crate::failures::Result<Self::Bound> {
        if self.is_bind_failing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(crate::failures::Failure::invalid_harness("scripted local bind failure"));
        }
        Ok(self.clone())
    }

    async fn dial(
        bound: &Self::Bound,
        peer: String,
        message: &ReplicaMessage,
        _timeout: std::time::Duration,
    ) -> crate::failures::Result<Self::Dialed> {
        bound.dials.lock().expect("dials").push((peer.clone(), tokio::time::Instant::now()));
        let reach = bound.reach.lock().expect("reach").get(&peer).copied().unwrap_or(Reach::Stopped);
        if reach == Reach::Stopped {
            std::future::pending::<()>().await;
        }
        Ok((reach, message.envelope_ref.clone()))
    }

    async fn exchange(
        dialed: Self::Dialed,
        _message: &ReplicaMessage,
        _timeout: std::time::Duration,
    ) -> crate::failures::Result<String> {
        let (reach, envelope_ref) = dialed;
        if reach == Reach::Slow {
            tokio::time::sleep(SLOW_EXCHANGE).await;
        }
        Ok(envelope_ref)
    }
}

fn bounds() -> ReplicaSendBounds {
    ReplicaSendBounds::from_transport_timeout(TRANSPORT_TIMEOUT).expect("send bounds")
}

/// Node A's fan-out to scripted peers B and C.
fn scripted_peers(b: Reach, c: Reach) -> (ScriptedLink, PeerFanout<ScriptedLink>) {
    let link = ScriptedLink::default();
    link.set(NODE_B, b);
    link.set(NODE_C, c);
    let peers = [NODE_B, NODE_C].map(|peer| (peer.to_owned(), peer.to_owned()));
    (link.clone(), PeerFanout::new(link, peers.into(), bounds()))
}

/// Leader A's heartbeat envelopes to B and C, in that order.
fn heartbeat_envelopes() -> [ReplicaMessageEnvelope; 2] {
    let (leader, _follower) = super::tests::elect_node_a();
    let heartbeat = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("heartbeat");
    [
        super::tests::sent_envelope_to(&heartbeat, NODE_B),
        super::tests::sent_envelope_to(&heartbeat, NODE_C),
    ]
}

// r[verify molten.consensus.raft_unreachable_peer_send_bound]
#[test]
fn send_bounds_derive_from_the_transport_timeout_and_deny_a_timeout_without_a_dial_bound() {
    let derived = bounds();
    assert_eq!(derived.exchange, TRANSPORT_TIMEOUT);
    assert_eq!(derived.dial, std::time::Duration::from_millis(250));
    assert_eq!(derived.redial_after, TRANSPORT_TIMEOUT);
    let zero = ReplicaSendBounds::from_transport_timeout(std::time::Duration::ZERO).expect_err("zero timeout");
    assert!(zero.to_string().contains("timeout must be positive"), "{zero}");
    let tiny = ReplicaSendBounds::from_transport_timeout(std::time::Duration::from_nanos(3)).expect_err("3 ns");
    assert!(tiny.to_string().contains("leaves no dial bound"), "{tiny}");
}

/// B never completes its dial: C's dial starts with the round while B's is pending, the heartbeat
/// round ends at the dial bound, B's send is a tolerated transport failure, and C's send is
/// delivered and observed.
// r[verify molten.consensus.raft_unreachable_peer_send_bound]
// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[tokio::test(start_paused = true)]
async fn a_peer_that_never_completes_its_dial_costs_the_round_only_the_dial_bound() {
    let (leader, _follower) = super::tests::elect_node_a();
    let (link, transport) = scripted_peers(Reach::Stopped, Reach::Live);
    let mut ports = super::iroh_tests::heartbeat::LeaderPorts {
        recording: super::executor_tests::RecordingPorts::default(),
        transport,
    };

    let started = tokio::time::Instant::now();
    let outcome = execute_replica_event(&leader, ReplicaEvent::HeartbeatTimeout, &mut ports).await;
    let round = started.elapsed();

    assert!(round >= bounds().dial, "the round ended at {round:?}, before the dial bound");
    assert!(round < bounds().exchange, "the stopped peer held the round for {round:?}");
    let live_dial = link.first_dial_of(NODE_C).duration_since(started);
    assert_eq!(live_dial, std::time::Duration::ZERO, "the live peer's dial waited {live_dial:?} behind B's");
    assert_eq!(link.first_dial_of(NODE_B), started);
    let ReplicaExecutionOutcome::Applied(executed) = outcome else {
        panic!("a lost heartbeat keeps the leader's authority: {outcome:?}")
    };
    assert_eq!(executed.transport_failures.len(), 1, "only the stopped peer's send fails");
    let failure = &executed.transport_failures[0];
    assert!(failure.diagnostic.contains("dial bound"), "{}", failure.diagnostic);
    let delivered = executed.observations.iter().filter(|observed| observed.kind == ReplicaEffectKind::Send);
    assert_eq!(delivered.count(), 1, "the live peer's send is observed");
    assert!(ports.recording.executed.contains(&ReplicaEffectKind::ArmHeartbeatTimer));
}

/// C is connected but its large frame takes longer than the dial bound: the round waits for it.
// r[verify molten.consensus.raft_unreachable_peer_send_bound]
#[tokio::test(start_paused = true)]
async fn a_connected_peer_with_a_slow_large_exchange_keeps_the_whole_transport_timeout() {
    let (link, mut round) = scripted_peers(Reach::Live, Reach::Slow);
    let [to_b, to_c] = heartbeat_envelopes();

    let started = tokio::time::Instant::now();
    let results = round.send(&[&to_b, &to_c]).await;
    let elapsed = started.elapsed();

    assert!(elapsed >= SLOW_EXCHANGE, "the slow exchange was cut after {elapsed:?}");
    let acknowledged: Vec<_> = results.into_iter().map(|result| result.expect("delivered")).collect();
    assert_eq!(
        acknowledged,
        [replica_message(&to_b), replica_message(&to_c)].map(|message| { message.expect("message").envelope_ref })
    );
    let again = round.send(&[&to_c]).await;
    assert!(again[0].is_ok(), "a slow but connected peer is not skipped");
    assert_eq!(link.dials_of(NODE_C), 2);
}

/// One failed dial never skips the next round and a completed dial resets the count; two failed
/// dials in a row skip the peer without a dial.
// r[verify molten.consensus.raft_unreachable_peer_send_bound]
#[tokio::test(start_paused = true)]
async fn one_failed_dial_never_skips_the_next_round_and_two_in_a_row_do() {
    let (link, mut round) = scripted_peers(Reach::Stopped, Reach::Live);
    let [to_b, _to_c] = heartbeat_envelopes();

    assert!(round.send(&[&to_b]).await[0].is_err(), "the first dial fails");
    link.set(NODE_B, Reach::Live);
    assert!(round.send(&[&to_b]).await[0].is_ok(), "one failed dial does not skip the next round");
    link.set(NODE_B, Reach::Stopped);
    assert!(round.send(&[&to_b]).await[0].is_err(), "the count restarts after a completed dial");
    assert!(round.send(&[&to_b]).await[0].is_err(), "the second failed dial in a row");
    assert_eq!(link.dials_of(NODE_B), 4, "every round so far dialled the peer");

    let skipped = round.send(&[&to_b]).await;
    let skip = skipped[0].as_ref().expect_err("skipped until its redial time");
    assert!(skip.to_string().contains("redial time"), "{skip}");
    assert_eq!(link.dials_of(NODE_B), 4, "no dial while the peer awaits its redial");
}

/// B is skipped after two failed dials until its redial interval ends, then is dialled again and
/// recovers; a recovered peer is dialled on every later round.
// r[verify molten.consensus.raft_unreachable_peer_send_bound]
#[tokio::test(start_paused = true)]
async fn a_skipped_peer_is_dialled_again_once_its_redial_interval_ends_and_recovers() {
    let (link, mut round) = scripted_peers(Reach::Stopped, Reach::Live);
    let [to_b, to_c] = heartbeat_envelopes();
    round.send(&[&to_b, &to_c]).await;
    let second = round.send(&[&to_b, &to_c]).await;
    assert!(second[0].is_err(), "the stopped peer fails its second dial");
    assert!(second[1].is_ok(), "the live peer is delivered");

    let skipped_at = tokio::time::Instant::now();
    let skipped = round.send(&[&to_b, &to_c]).await;
    let skipped_round = skipped_at.elapsed();
    assert!(skipped_round < bounds().dial, "the skipped peer held the round for {skipped_round:?}");
    assert!(skipped[0].is_err(), "skipped until its redial time");
    tokio::time::advance(bounds().redial_after - std::time::Duration::from_millis(1)).await;
    assert!(round.send(&[&to_b]).await[0].is_err(), "still skipped just before its redial time");
    assert_eq!(link.dials_of(NODE_B), 2, "no dial while the peer awaits its redial");

    tokio::time::advance(std::time::Duration::from_millis(1)).await;
    link.set(NODE_B, Reach::Live);
    assert!(round.send(&[&to_b]).await[0].is_ok(), "the restarted peer is dialled again and delivered");
    assert!(round.send(&[&to_b]).await[0].is_ok(), "a recovered peer is not skipped");
    assert_eq!(link.dials_of(NODE_B), 4);
}

/// A local bind failure fails the round's sends without dialling and without counting against
/// any peer: after one failed dial and two failed binds, B is still dialled.
// r[verify molten.consensus.raft_unreachable_peer_send_bound]
#[tokio::test(start_paused = true)]
async fn a_local_bind_failure_never_counts_as_a_failed_dial() {
    let (link, mut round) = scripted_peers(Reach::Stopped, Reach::Live);
    let [to_b, to_c] = heartbeat_envelopes();
    assert!(round.send(&[&to_b]).await[0].is_err(), "one failed dial");

    link.fail_binds(true);
    for _ in 0..2 {
        let failed = round.send(&[&to_b, &to_c]).await;
        let failure = failed[1].as_ref().expect_err("no endpoint to send from");
        assert!(failure.to_string().contains("local bind"), "{failure}");
    }
    assert_eq!(link.dials_of(NODE_C), 0, "nothing is dialled without a bound endpoint");

    link.fail_binds(false);
    link.set(NODE_B, Reach::Live);
    let sent = round.send(&[&to_b, &to_c]).await;
    assert!(sent[0].is_ok(), "the bind failures did not skip B");
    assert!(sent[1].is_ok(), "C is delivered once the endpoint binds");
    assert_eq!(link.dials_of(NODE_B), 2);
}
