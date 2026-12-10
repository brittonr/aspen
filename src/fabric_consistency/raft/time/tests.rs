use super::*;
use crate::fabric_time::CryptographicEntropySource;

const GENERATION: u64 = 1;
const HEARTBEAT_TICKS: u64 = 1;
const ELECTION_MIN_TICKS: u64 = 2;
const ELECTION_MAX_TICKS: u64 = 3;
const TICK_MILLISECONDS: u64 = 1;
const EVENT_TIMEOUT_MILLISECONDS: u64 = 200;
const EVENT_QUIET_MILLISECONDS: u64 = 20;
const EVENT_POLL_MILLISECONDS: u64 = 1;
const TIME_TEST_EVENT_CAPACITY: usize = 1;
const ENTROPY_BINDING_LABEL: &str = "admitted-entropy-binding";
/// A follower at term 1 re-arming for a leader message.
const FOLLOWER: ElectionArm = ElectionArm {
    term: 1,
    role: ReplicaRole::Follower,
    is_after_timeout: false,
};

#[derive(Debug, Default)]
struct FixedEntropySource;

impl CryptographicEntropySource for FixedEntropySource {
    fn source_id(&self) -> &'static str {
        "fixed-live-raft-test-source"
    }

    fn fill_secret(&mut self, output: &mut [u8]) -> crate::fabric::FabricPortResult<()> {
        output.fill(0);
        Ok(())
    }
}

// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn tokio_replica_port_delivers_entropy_bound_election_and_heartbeat_events() {
    let (mut port, mut receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");

    let timer_ref = super::tests::test_ref("election-timer-token");
    let election_evidence = port.arm_election_timer(&timer_ref, FOLLOWER).expect("election timer");
    assert!(election_evidence.starts_with("blake3:"));
    let election_event =
        tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), receiver.recv())
            .await
            .expect("bounded election wait")
            .expect("election event");
    let ReplicaEvent::ElectionTimeout {
        timer_ref: delivered_timer_ref,
    } = election_event
    else {
        panic!("expected election timeout");
    };
    assert_eq!(delivered_timer_ref, timer_ref);

    let heartbeat_evidence = port.arm_heartbeat_timer().expect("heartbeat timer");
    assert!(heartbeat_evidence.starts_with("blake3:"));
    let heartbeat_event =
        tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), receiver.recv())
            .await
            .expect("bounded heartbeat wait")
            .expect("heartbeat event");
    assert_eq!(heartbeat_event, ReplicaEvent::HeartbeatTimeout);
}

// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn rearming_election_timer_cancels_the_superseded_delivery() {
    let (mut port, mut receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");

    port.arm_election_timer(&super::tests::test_ref("superseded-timer-token"), FOLLOWER)
        .expect("first timer");
    let replacement_timer_ref = super::tests::test_ref("replacement-timer-token");
    port.arm_election_timer(&replacement_timer_ref, FOLLOWER).expect("replacement timer");
    let delivered = tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), receiver.recv())
        .await
        .expect("bounded replacement wait")
        .expect("replacement event");
    assert_eq!(delivered, ReplicaEvent::ElectionTimeout {
        timer_ref: replacement_timer_ref,
    });
    tokio::time::sleep(std::time::Duration::from_millis(EVENT_QUIET_MILLISECONDS)).await;
    assert!(receiver.try_recv().is_err());
}

// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn full_event_queue_parks_timer_delivery_until_drained() {
    let (mut port, mut receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");
    let timer_ref = super::tests::test_ref("backpressured-timer-token");
    // The heartbeat fills the queue; the election timer armed afterwards parks behind it. Arming the
    // election timer cancels only a heartbeat task that has not yet delivered.
    port.arm_heartbeat_timer().expect("heartbeat timer");
    tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), async {
        while receiver.len() < TIME_TEST_EVENT_CAPACITY {
            tokio::time::sleep(std::time::Duration::from_millis(EVENT_POLL_MILLISECONDS)).await;
        }
    })
    .await
    .expect("queue fills to capacity");
    port.arm_election_timer(&timer_ref, FOLLOWER).expect("election timer");
    tokio::time::sleep(std::time::Duration::from_millis(EVENT_QUIET_MILLISECONDS)).await;
    assert_eq!(receiver.len(), TIME_TEST_EVENT_CAPACITY);

    let mut delivered = Vec::with_capacity(TIME_TEST_EVENT_CAPACITY + 1);
    for _event in 0..=TIME_TEST_EVENT_CAPACITY {
        let event = tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), receiver.recv())
            .await
            .expect("bounded parked delivery wait")
            .expect("parked timer event");
        delivered.push(event);
    }
    assert_eq!(delivered, vec![ReplicaEvent::HeartbeatTimeout, ReplicaEvent::ElectionTimeout {
        timer_ref
    }]);
    assert!(receiver.try_recv().is_err());
}

// r[verify molten.consensus.raft_timer_lifecycle_safety]
#[tokio::test(start_paused = true)]
async fn arming_heartbeats_on_election_win_cancels_the_pending_election_timer() {
    let (mut port, mut receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");
    port.arm_election_timer(&super::tests::test_ref("candidate-election-timer"), FOLLOWER)
        .expect("candidate timer");
    port.arm_heartbeat_timer().expect("leader heartbeat timer");
    let delivered = tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), receiver.recv())
        .await
        .expect("bounded heartbeat wait")
        .expect("heartbeat event");
    assert_eq!(delivered, ReplicaEvent::HeartbeatTimeout);
    // Well past the largest election delay: the candidate's election timer never fires at the leader.
    tokio::time::sleep(std::time::Duration::from_millis(EVENT_QUIET_MILLISECONDS)).await;
    assert!(receiver.try_recv().is_err());
}

// r[verify molten.consensus.raft_timer_lifecycle_safety]
#[tokio::test(start_paused = true)]
async fn arming_an_election_timer_on_step_down_cancels_the_pending_heartbeat() {
    let (mut port, mut receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");
    port.arm_heartbeat_timer().expect("leader heartbeat timer");
    let follower_timer_ref = super::tests::test_ref("follower-election-timer");
    port.arm_election_timer(&follower_timer_ref, FOLLOWER).expect("follower timer");
    let delivered = tokio::time::timeout(std::time::Duration::from_millis(EVENT_TIMEOUT_MILLISECONDS), receiver.recv())
        .await
        .expect("bounded election wait")
        .expect("election event");
    assert_eq!(delivered, ReplicaEvent::ElectionTimeout {
        timer_ref: follower_timer_ref,
    });
    tokio::time::sleep(std::time::Duration::from_millis(EVENT_QUIET_MILLISECONDS)).await;
    assert!(receiver.try_recv().is_err());
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn tokio_replica_port_denies_unsafe_timer_bounds_before_activation() {
    let result = port(HEARTBEAT_TICKS, HEARTBEAT_TICKS, ELECTION_MAX_TICKS);
    let error = result.err().expect("unsafe bounds must deny");
    assert!(error.to_string().contains("heartbeat < election minimum"));
}

// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn tokio_replica_port_denies_malformed_timer_token_without_delivery() {
    let (mut port, mut receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");
    let error = port
        .arm_election_timer("malformed-timer-token", FOLLOWER)
        .expect_err("malformed timer token must deny");
    assert!(error.to_string().contains("content ref"), "unexpected error: {error}");
    assert!(receiver.try_recv().is_err());
}

/// Election draws the live test profile's entropy budget admits.
fn draw_budget() -> u64 {
    let draw_bytes = crate::fabric_time::EntropyRequest::BoundedChoice { upper_exclusive: 2 }.requested_bytes();
    let budget = crate::fabric_time::tests::live_profile().profile.max_entropy_total_bytes;
    budget.checked_div(draw_bytes).expect("a positive draw size")
}

/// Arm fired timers until the entropy budget denies one; return how many drew a delay. Exhaustion
/// is reported as an error, never ignored.
fn remaining_draws(port: &mut TokioReplicaPort<FixedEntropySource>) -> u64 {
    let timer_ref = super::tests::test_ref("budget-election-timer");
    let fired = ElectionArm {
        is_after_timeout: true,
        ..FOLLOWER
    };
    let mut draws = 0;
    loop {
        match port.arm_election_timer(&timer_ref, fired) {
            Ok(_evidence) => draws += 1,
            Err(error) => {
                assert!(error.to_string().contains("TotalLimitExceeded"), "unexpected error: {error}");
                return draws;
            }
        }
        assert!(draws <= draw_budget(), "the entropy budget must end the draws");
    }
}

// r[verify molten.consensus.raft_timer_lifecycle_safety]
#[tokio::test(start_paused = true)]
async fn leader_messages_in_one_term_keep_the_drawn_election_delay() {
    let (mut port, _receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");
    let timer_ref = super::tests::test_ref("heartbeat-rearmed-timer");
    // Many more re-arms than the budget's draws: one follower term draws one delay.
    for _heartbeat in 0..draw_budget() * 8 {
        port.arm_election_timer(&timer_ref, FOLLOWER).expect("heartbeat re-arm");
    }
    assert_eq!(remaining_draws(&mut port), draw_budget() - 1);
}

// r[verify molten.consensus.raft_timer_lifecycle_safety]
#[tokio::test(start_paused = true)]
async fn a_fired_timer_a_new_term_and_a_new_role_each_draw_a_fresh_delay() {
    let (mut port, _receiver) =
        port(HEARTBEAT_TICKS, ELECTION_MIN_TICKS, ELECTION_MAX_TICKS).expect("Tokio replica time port");
    let timer_ref = super::tests::test_ref("fresh-election-timer");
    let arms = [
        FOLLOWER,
        FOLLOWER,
        ElectionArm {
            is_after_timeout: true,
            ..FOLLOWER
        },
        ElectionArm { term: 2, ..FOLLOWER },
        ElectionArm {
            term: 2,
            role: ReplicaRole::Candidate,
            is_after_timeout: false,
        },
    ];
    for arm in arms {
        port.arm_election_timer(&timer_ref, arm).expect("election arm");
    }
    // The repeated follower arm kept its delay; the fired timer, the term and the role drew anew.
    assert_eq!(remaining_draws(&mut port), draw_budget() - 4);
}

fn port(
    heartbeat_ticks: u64,
    election_min_ticks: u64,
    election_max_ticks: u64,
) -> crate::failures::Result<(TokioReplicaPort<FixedEntropySource>, tokio::sync::mpsc::Receiver<ReplicaEvent>)> {
    let (sender, receiver) = tokio::sync::mpsc::channel(TIME_TEST_EVENT_CAPACITY);
    let profile = crate::fabric_time::tests::live_profile().profile;
    let config = TokioReplicaConfig {
        profile,
        generation: GENERATION,
        service_id: "raft-service".to_string(),
        capability_ref: super::tests::test_ref("raft-time-capability"),
        entropy_binding_ref: entropy_binding_ref(),
        tick_duration: std::time::Duration::from_millis(TICK_MILLISECONDS),
        heartbeat_ticks,
        election_min_ticks,
        election_max_ticks,
    };
    Ok((TokioReplicaPort::new(config, FixedEntropySource, sender)?, receiver))
}

fn entropy_binding_ref() -> String {
    super::tests::test_ref(ENTROPY_BINDING_LABEL)
}
