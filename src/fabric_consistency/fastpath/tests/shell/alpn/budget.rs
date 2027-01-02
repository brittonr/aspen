//! The Raft ingress delivery budget bounds fast-path frames too: a spent budget stops polling until
//! its window refills, and a rejected connection is counted without spending the budget.

type Frame = crate::fabric_consistency::raft::ReceivedFastPathFrame;
type Polled = crate::fabric_consistency::raft::PolledReplicaFrame<Frame>;
type Rejected = crate::fabric_consistency::raft::RejectedReplicaFrame;

const BUDGET: u64 = 2;

/// Fast-path frames from a script; an exhausted script idles for the accept deadline.
struct ScriptedFastPath {
    frames: std::collections::VecDeque<Polled>,
    polls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::fabric_consistency::raft::ReplicaFrameSource for ScriptedFastPath {
    type Frame = Frame;

    fn poll_frame<'a>(
        &'a mut self,
        _session_ref: &'a str,
        timeout: std::time::Duration,
    ) -> crate::fabric_consistency::raft::ReplicaFrameFuture<'a, Frame> {
        self.polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let next = self.frames.pop_front();
        Box::pin(async move {
            let Some(frame) = next else {
                tokio::time::sleep(timeout).await;
                return Ok(Ok(None));
            };
            Ok(frame)
        })
    }

    fn retire_abandoned_sessions(&mut self) -> crate::failures::Result<u64> {
        Ok(0)
    }
}

fn scripted_frame(label: &str) -> Frame {
    let label_ref = super::super::test_ref(label);
    debug_assert!(!label.is_empty());
    debug_assert!(!label_ref.is_empty());
    Frame {
        payload: super::frame_bytes(super::NODE_A),
        peer_id: super::NODE_A.to_owned(),
        transport_evidence: crate::fabric_transport::FrameEvidence {
            role: crate::fabric_transport::EndpointParticipantRole::Listener,
            descriptor_ref: super::super::test_ref("scripted-descriptor"),
            session_ref: super::super::test_ref("scripted-session"),
            request_ref: label_ref.clone(),
            payload_ref: label_ref.clone(),
            acknowledgement_ref: label_ref,
            remote_transport_identity_ref: super::super::test_ref("scripted-peer"),
            payload_bytes: 1,
            delivery: crate::fabric_transport::DeliveryOutcome::Delivered,
            retry: crate::fabric_transport::RetryDisposition::NotApplicable,
            automatic_retry_count: 0,
            terminal_class: crate::fabric_transport::SessionTerminalClass::Clean,
            cleanup_evidence_ref: super::super::test_ref("scripted-cleanup"),
        },
    }
}

fn spoofed() -> Polled {
    Err(Rejected::Unauthenticated(crate::failures::Failure::invalid_harness(
        "fast-path frame sender differs from the authenticated remote endpoint's admitted peer",
    )))
}

fn delivered(frame: &Frame) -> &str {
    &frame.transport_evidence.acknowledgement_ref
}

// r[verify molten.consensus.long_running_service_bounds]
// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test(start_paused = true)]
async fn ingress_spends_the_raft_delivery_allowance_and_refills_per_window() {
    let polls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let frames = vec![
        spoofed(),
        Ok(Some(scripted_frame("first"))),
        Ok(Some(scripted_frame("second"))),
        Ok(Some(scripted_frame("third"))),
    ];
    let source = ScriptedFastPath {
        frames: frames.into(),
        polls: std::sync::Arc::clone(&polls),
    };
    let mut pump = crate::fabric_consistency::raft::ReplicaIngressPump::spawn_source(
        source,
        crate::fabric_consistency::raft::ReplicaIngressConfig {
            session_ref: super::super::test_ref("scripted-session"),
            accept_timeout: super::timeout(),
            event_cap: super::INGRESS_CAPACITY,
            delivery_cap: BUDGET,
            delivery_window: super::DELIVERY_WINDOW,
        },
    )
    .expect("scripted fast-path pump");
    let started = tokio::time::Instant::now();
    assert_eq!(delivered(&pump.next().await.expect("first")), super::super::test_ref("first"));
    assert_eq!(delivered(&pump.next().await.expect("second")), super::super::test_ref("second"));
    let early = tokio::time::timeout(super::DELIVERY_WINDOW / 2, pump.next()).await;
    assert!(early.is_err(), "a spent budget delivers nothing before its window ends");
    assert_eq!(polls.load(std::sync::atomic::Ordering::SeqCst), 3, "the rejection spent no delivery");
    let third = pump.next().await.expect("delivery after the refill");
    assert!(started.elapsed() >= super::DELIVERY_WINDOW);
    assert_eq!(delivered(&third), super::super::test_ref("third"));
    assert_eq!(pump.dropped_frames(), 1);
    assert_eq!(pump.authentication_failures(), 1);
    pump.shutdown().await.expect("ingress still running");
}
