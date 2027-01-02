mod cases;
mod egress;
pub(super) mod heartbeat;
mod teardown;

use super::*;

pub(super) const NODE_B: &str = "node-b";
pub(super) const POSITIVE_TIMEOUT_SECONDS: u64 = 1;
const INGRESS_TEST_CAPACITY: usize = 4;
const INGRESS_TEST_DELIVERY_LIMIT: u64 = 4;
const INGRESS_TEST_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn transport_denies_empty_peer_registry() {
    let error = ReplicaTransportPort::new(
        super::tests::test_ref("empty-Iroh-peer-registry"),
        std::collections::BTreeMap::new(),
        std::time::Duration::from_secs(POSITIVE_TIMEOUT_SECONDS),
    )
    .expect_err("empty peer registry must deny");
    assert!(error.to_string().contains("at least one admitted peer"));
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn ingress_config_admits_bounded_values_and_denies_zero_capacity() {
    let valid = ReplicaIngressConfig {
        session_ref: super::tests::test_ref("ingress-session"),
        accept_timeout: std::time::Duration::from_secs(POSITIVE_TIMEOUT_SECONDS),
        event_cap: INGRESS_TEST_CAPACITY,
        delivery_cap: INGRESS_TEST_DELIVERY_LIMIT,
        delivery_window: INGRESS_TEST_WINDOW,
    };
    assert!(super::iroh::pump::validate_ingress_config(&valid).is_ok());
    let mut invalid = valid.clone();
    invalid.event_cap = 0;
    let error = super::iroh::pump::validate_ingress_config(&invalid).expect_err("zero ingress capacity must deny");
    assert!(error.to_string().contains("capacity"));
    let mut no_window = valid;
    no_window.delivery_window = std::time::Duration::ZERO;
    let error = super::iroh::pump::validate_ingress_config(&no_window).expect_err("zero delivery window must deny");
    assert!(error.to_string().contains("window"));
}

// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn ingress_shutdown_cancels_accept_and_returns_the_listener() {
    let listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let pump = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: super::tests::test_ref("ingress-cancellation-session"),
        accept_timeout: std::time::Duration::from_secs(
            crate::fabric_transport::cross_process::tests::TEST_TIMEOUT_SECONDS,
        ),
        event_cap: INGRESS_TEST_CAPACITY,
        delivery_cap: INGRESS_TEST_DELIVERY_LIMIT,
        delivery_window: INGRESS_TEST_WINDOW,
    })
    .expect("ingress pump");
    let listener = pump.shutdown().await.expect("cancelled ingress listener");
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("ingress listener cleanup");
}

#[tokio::test]
async fn idle_ingress_keeps_its_delivery_budget_and_accepts_a_later_frame() {
    let group = super::tests::active_group();
    let state = super::tests::started_state(&group, super::tests::NODE_A);
    let election = apply_replica_event(&state, ReplicaEvent::ElectionTimeout {
        timer_ref: state.active_election_timer_ref.clone(),
    })
    .expect("election");
    let envelope = super::tests::sent_envelope_to(&election, NODE_B);
    let listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let input = crate::fabric_transport::cross_process::tests::client_input_for(
        listener.handoff().clone(),
        super::tests::NODE_A,
    );
    let mut pump = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: input.session_ref.clone(),
        accept_timeout: std::time::Duration::from_secs(POSITIVE_TIMEOUT_SECONDS),
        event_cap: 1,
        delivery_cap: 2,
        delivery_window: INGRESS_TEST_WINDOW,
    })
    .expect("pump");
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let mut transport = ReplicaTransportPort::new(
        super::tests::test_ref("idle-ingress-protocol"),
        [(NODE_B.to_owned(), input)].into_iter().collect(),
        std::time::Duration::from_secs(POSITIVE_TIMEOUT_SECONDS),
    )
    .expect("transport");
    let (sent, received) = tokio::join!(transport.send(&envelope), pump.next());
    let received = received.expect("frame after idle");
    assert_eq!(sent.expect("delivered frame"), received.transport_evidence.acknowledgement_ref);
    assert_eq!(received.event, ReplicaEvent::Message { envelope });
    let listener = pump.shutdown().await.expect("idle waits did not exhaust deliveries");
    assert_eq!(listener.state().accepted_sessions, 1);
    assert_eq!(listener.state().active_sessions, 0);
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("cleanup");
}

// r[verify molten.fabric_consistency.live_service_ports]
// r[verify molten.fabric_consistency.live_raft]
#[tokio::test]
async fn canonical_envelope_crosses_admitted_listener() {
    let group = super::tests::active_group();
    let node_a = super::tests::started_state(&group, super::tests::NODE_A);
    let election = apply_replica_event(&node_a, ReplicaEvent::ElectionTimeout {
        timer_ref: node_a.active_election_timer_ref.clone(),
    })
    .expect("election transition");
    let first_envelope = super::tests::sent_envelope_to(&election, NODE_B);
    let second_election = apply_replica_event(&election.next, ReplicaEvent::ElectionTimeout {
        timer_ref: election.next.active_election_timer_ref.clone(),
    })
    .expect("second election transition");
    let second_envelope = super::tests::sent_envelope_to(&second_election, NODE_B);

    let mut listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let endpoint = listener.handoff().clone();
    let input = crate::fabric_transport::cross_process::tests::client_input_for(endpoint, super::tests::NODE_A);
    let session_ref = input.session_ref.clone();
    let mut peers = std::collections::BTreeMap::new();
    peers.insert(NODE_B.to_string(), input);
    let timeout = std::time::Duration::from_secs(crate::fabric_transport::cross_process::tests::TEST_TIMEOUT_SECONDS);
    let mut transport = ReplicaTransportPort::new(super::tests::test_ref("Raft-Iroh-protocol"), peers, timeout)
        .expect("Raft Iroh transport");
    let envelopes = [first_envelope, second_envelope];
    let mut request_refs = Vec::with_capacity(envelopes.len());
    for envelope in envelopes {
        let refs = replica_transport_refs(&envelope).expect("transport refs");
        let send = transport.send(&envelope);
        let receive = receive_replica_event(&mut listener, &session_ref, timeout);
        let (send, receive) = tokio::join!(send, receive);
        let acknowledgement_ref = send.expect("sent Raft frame");
        let received = receive.expect("received Raft frame");

        assert_eq!(acknowledgement_ref, received.transport_evidence.acknowledgement_ref);
        assert_eq!(received.transport_evidence.request_ref, refs.request_ref);
        assert_eq!(received.event, ReplicaEvent::Message { envelope });
        request_refs.push(refs.request_ref);
    }
    assert_ne!(request_refs[0], request_refs[1]);
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("listener cleanup");
}

// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn malformed_payload_is_denied_before_transport_acknowledgement() {
    let mut listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let endpoint = listener.handoff().clone();
    let input = crate::fabric_transport::cross_process::tests::client_input(endpoint);
    let session_ref = input.session_ref.clone();
    let timeout = std::time::Duration::from_secs(crate::fabric_transport::cross_process::tests::TEST_TIMEOUT_SECONDS);

    let send = crate::fabric_transport::exchange_frame(input, b"not-a-canonical-raft-frame", timeout);
    let receive = receive_replica_event(&mut listener, &session_ref, timeout);
    let (send, receive) = tokio::join!(send, receive);

    assert!(send.is_err());
    assert!(receive.is_err());
    assert_eq!(listener.state().active_sessions, 0);
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("listener cleanup");
}

/// Frames from a script; an exhausted script idles for the accept deadline like a quiet listener.
struct ScriptedFrames {
    frames: std::collections::VecDeque<crate::failures::Result<PolledReplicaFrame>>,
    polls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl ReplicaFrameSource for ScriptedFrames {
    type Frame = ReceivedReplicaEvent;

    fn poll_frame<'a>(&'a mut self, _session_ref: &'a str, timeout: std::time::Duration) -> ReplicaFrameFuture<'a> {
        self.polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let next = self.frames.pop_front();
        Box::pin(async move {
            let Some(frame) = next else {
                tokio::time::sleep(timeout).await;
                return Ok(Ok(None));
            };
            frame
        })
    }

    fn retire_abandoned_sessions(&mut self) -> crate::failures::Result<u64> {
        Ok(0)
    }
}

fn scripted_event(label: &str) -> ReceivedReplicaEvent {
    let group = super::tests::active_group();
    let state = super::tests::started_state(&group, super::tests::NODE_A);
    let election = apply_replica_event(&state, ReplicaEvent::ElectionTimeout {
        timer_ref: state.active_election_timer_ref.clone(),
    })
    .expect("election");
    debug_assert!(!label.is_empty());
    debug_assert!(!election.effects.is_empty());
    ReceivedReplicaEvent {
        event: ReplicaEvent::Message {
            envelope: super::tests::sent_envelope_to(&election, NODE_B),
        },
        transport_evidence: crate::fabric_transport::FrameEvidence {
            role: crate::fabric_transport::EndpointParticipantRole::Listener,
            descriptor_ref: super::tests::test_ref("scripted-descriptor"),
            session_ref: super::tests::test_ref("scripted-session"),
            request_ref: super::tests::test_ref(label),
            payload_ref: super::tests::test_ref(label),
            acknowledgement_ref: super::tests::test_ref(label),
            remote_transport_identity_ref: super::tests::test_ref("scripted-peer"),
            payload_bytes: 1,
            delivery: crate::fabric_transport::DeliveryOutcome::Delivered,
            retry: crate::fabric_transport::RetryDisposition::NotApplicable,
            automatic_retry_count: 0,
            terminal_class: crate::fabric_transport::SessionTerminalClass::Clean,
            cleanup_evidence_ref: super::tests::test_ref("scripted-cleanup"),
        },
    }
}

fn scripted_pump(
    frames: Vec<crate::failures::Result<PolledReplicaFrame>>,
    delivery_cap: u64,
) -> (ReplicaIngressPump<ScriptedFrames>, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let polls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let source = ScriptedFrames {
        frames: frames.into(),
        polls: std::sync::Arc::clone(&polls),
    };
    let pump = ReplicaIngressPump::spawn_source(source, ReplicaIngressConfig {
        session_ref: super::tests::test_ref("scripted-session"),
        accept_timeout: std::time::Duration::from_secs(POSITIVE_TIMEOUT_SECONDS),
        event_cap: INGRESS_TEST_CAPACITY,
        delivery_cap: delivery_cap,
        delivery_window: INGRESS_TEST_WINDOW,
    })
    .expect("scripted pump");
    (pump, polls)
}

// r[verify molten.consensus.long_running_service_bounds]
#[tokio::test(start_paused = true)]
async fn spent_ingress_budget_pauses_polling_until_its_window_refills() {
    let frames = ["first", "second", "third"].map(|label| Ok(Ok(Some(scripted_event(label)))));
    let (mut pump, polls) = scripted_pump(frames.into(), 2);
    let started = tokio::time::Instant::now();
    pump.next().await.expect("first delivery");
    pump.next().await.expect("second delivery");
    let early = tokio::time::timeout(INGRESS_TEST_WINDOW / 2, pump.next()).await;
    assert!(early.is_err(), "a spent budget delivers nothing before its window ends");
    assert_eq!(polls.load(std::sync::atomic::Ordering::SeqCst), 2, "a spent budget stops polling");
    let third = pump.next().await.expect("delivery after refill");
    assert!(started.elapsed() >= INGRESS_TEST_WINDOW);
    assert_eq!(third.transport_evidence.request_ref, super::tests::test_ref("third"));
    assert_eq!(pump.dropped_frames(), 0);
}

// r[verify molten.consensus.long_running_service_bounds]
#[tokio::test(start_paused = true)]
async fn undecodable_frame_is_dropped_and_counted_and_ingress_continues() {
    let frames = vec![
        Ok(Err(RejectedReplicaFrame::Connection(crate::failures::Failure::invalid_harness(
            "undecodable payload",
        )))),
        Ok(Ok(Some(scripted_event("after-malformed")))),
    ];
    let (mut pump, _polls) = scripted_pump(frames, INGRESS_TEST_DELIVERY_LIMIT);
    let delivered = pump.next().await.expect("valid frame after the malformed one");
    assert_eq!(delivered.transport_evidence.request_ref, super::tests::test_ref("after-malformed"));
    assert_eq!(pump.dropped_frames(), 1);
    pump.shutdown().await.expect("ingress still running");
}

// r[verify molten.consensus.long_running_service_bounds]
#[tokio::test(start_paused = true)]
async fn transport_failure_ends_ingress_with_its_error() {
    let frames = vec![Err(crate::failures::Failure::invalid_harness(
        "listener closed before accept",
    ))];
    let (mut pump, _polls) = scripted_pump(frames, INGRESS_TEST_DELIVERY_LIMIT);
    assert!(pump.next().await.is_err(), "ingress ends after a transport failure");
    let error = pump.shutdown().await.err().expect("transport failure is the pump result");
    assert!(error.to_string().contains("listener closed before accept"));
}
