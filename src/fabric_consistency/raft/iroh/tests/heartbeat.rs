use super::*;

/// Transport timeout of the leader's sends. Its dial bound, a quarter of it, is how long the
/// stopped peer can hold its send.
const SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
/// The dial bound of [`SEND_TIMEOUT`]: the stopped peer's send ends by then.
const DIAL_BOUND: std::time::Duration = std::time::Duration::from_secs(2);
/// Bound on the live follower hearing the heartbeat: half the stopped peer's dial bound, which a
/// sequential round would have to wait out first.
const HEARTBEAT_BOUND: std::time::Duration = std::time::Duration::from_secs(1);
/// Scheduling slack on a loaded host for the whole round.
const ROUND_SLACK: std::time::Duration = std::time::Duration::from_secs(1);
const STALLED_SECRET_BYTE: u8 = 41;
const LIVE_SECRET_BYTE: u8 = 42;

/// The leader's live ports: recording durability, time, application and control, and the
/// transport under test (the real Iroh transport, or a scripted peer round).
pub(in crate::fabric_consistency::raft) struct LeaderPorts<T = ReplicaTransportPort> {
    pub(in crate::fabric_consistency::raft) recording: super::super::executor_tests::RecordingPorts,
    pub(in crate::fabric_consistency::raft) transport: T,
}

impl<T> ReplicaDurabilityEffects for LeaderPorts<T> {
    fn persist_rebuild_marker(&mut self, rebuild: Option<RebuildCause>) -> crate::failures::Result<String> {
        self.recording.persist_rebuild_marker(rebuild)
    }

    fn persist_hard_state(
        &mut self,
        term: u64,
        voted_for: Option<&str>,
        is_recovery_required: bool,
    ) -> crate::failures::Result<String> {
        self.recording.persist_hard_state(term, voted_for, is_recovery_required)
    }

    fn persist_entries(
        &mut self,
        truncate_from: Option<u64>,
        entries: &[ReplicatedEntry],
    ) -> crate::failures::Result<String> {
        self.recording.persist_entries(truncate_from, entries)
    }

    fn flush_log(&mut self, through_index: u64) -> crate::failures::Result<String> {
        self.recording.flush_log(through_index)
    }

    fn persist_commit(&mut self, through_index: u64) -> crate::failures::Result<String> {
        self.recording.persist_commit(through_index)
    }

    fn persist_snapshot(
        &mut self,
        snapshot: &ReplicaSnapshot,
        is_suffix_retained: bool,
        retained: &ReplicaRetainedState<'_>,
    ) -> crate::failures::Result<String> {
        self.recording.persist_snapshot(snapshot, is_suffix_retained, retained)
    }
}

impl<T: ReplicaTransportEffects> ReplicaTransportEffects for LeaderPorts<T> {
    fn send_round<'a>(&'a mut self, envelopes: &'a [&'a ReplicaMessageEnvelope]) -> ReplicaSendRoundFuture<'a> {
        self.transport.send_round(envelopes)
    }
}

impl<T> ReplicaTimeEffects for LeaderPorts<T> {
    fn arm_election_timer(&mut self, timer_ref: &str, arm: ElectionArm) -> crate::failures::Result<String> {
        self.recording.arm_election_timer(timer_ref, arm)
    }

    fn arm_heartbeat_timer(&mut self) -> crate::failures::Result<String> {
        self.recording.arm_heartbeat_timer()
    }
}

impl<T> ReplicaApplicationEffects for LeaderPorts<T> {
    fn restore_snapshot(&mut self, snapshot: &ReplicaSnapshot) -> crate::failures::Result<String> {
        self.recording.restore_snapshot(snapshot)
    }

    fn apply_committed(&mut self, entries: &[ReplicatedEntry]) -> crate::failures::Result<String> {
        self.recording.apply_committed(entries)
    }
}

impl<T> ReplicaControlEffects for LeaderPorts<T> {
    fn proposal_outcome(
        &mut self,
        request_ref: &str,
        disposition: ProposalDisposition,
        committed_index: Option<u64>,
    ) -> crate::failures::Result<String> {
        self.recording.proposal_outcome(request_ref, disposition, committed_index)
    }

    fn read_outcome(
        &mut self,
        request_ref: &str,
        mode: crate::fabric_consistency::ReadMode,
        disposition: ReadDisposition,
        observed_index: u64,
    ) -> crate::failures::Result<String> {
        self.recording.read_outcome(request_ref, mode, disposition, observed_index)
    }

    fn lifecycle_changed(&mut self, lifecycle: ReplicaLifecycle) -> crate::failures::Result<String> {
        self.recording.lifecycle_changed(lifecycle)
    }
}

/// Node A's admitted client towards `endpoint`.
fn node_a_input(endpoint: crate::fabric_transport::Endpoint) -> crate::fabric_transport::ClientInput {
    crate::fabric_transport::cross_process::tests::client_input_for(endpoint, super::super::tests::NODE_A)
}

/// Node B sorts first and is stopped, so its dial never completes; node C is live. The heartbeat
/// reaches C while B's dial is still pending, and the round ends within B's dial bound.
// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[tokio::test]
async fn a_stalled_voter_does_not_delay_the_leader_tick_to_a_live_follower() {
    let (leader, _follower) = super::super::tests::elect_node_a();
    let stalled = crate::fabric_transport::cross_process::tests::listener_with_secret(STALLED_SECRET_BYTE)
        .await
        .expect("stalled listener");
    let stalled_endpoint = stalled.handoff().clone();
    drop(stalled);
    let mut live = crate::fabric_transport::cross_process::tests::listener_with_secret(LIVE_SECRET_BYTE)
        .await
        .expect("live listener");
    let live_input = node_a_input(live.handoff().clone());
    let session_ref = live_input.session_ref.clone();
    let peers = [
        (NODE_B.to_owned(), node_a_input(stalled_endpoint)),
        (super::super::tests::NODE_C.to_owned(), live_input),
    ];
    let transport =
        ReplicaTransportPort::new(super::super::tests::test_ref("heartbeat-round"), peers.into(), SEND_TIMEOUT)
            .expect("transport");
    let mut ports = LeaderPorts {
        recording: super::super::executor_tests::RecordingPorts::default(),
        transport,
    };

    let started = tokio::time::Instant::now();
    let heartbeat = execute_replica_event(&leader, ReplicaEvent::HeartbeatTimeout, &mut ports);
    let heard = async {
        let received = receive_replica_event(&mut live, &session_ref, SEND_TIMEOUT).await;
        (received, started.elapsed())
    };
    let (outcome, (received, heard_after)) = tokio::join!(heartbeat, heard);
    let round = started.elapsed();

    let received = received.expect("the live follower hears the heartbeat");
    assert!(
        matches!(received.event, ReplicaEvent::Message { ref envelope } if envelope.to == super::super::tests::NODE_C)
    );
    assert!(heard_after < HEARTBEAT_BOUND, "the live follower waited {heard_after:?} behind the stalled voter");
    assert!(round < DIAL_BOUND + ROUND_SLACK, "the round took {round:?}");
    let ReplicaExecutionOutcome::Applied(executed) = outcome else {
        panic!("a lost heartbeat keeps the leader's authority: {outcome:?}")
    };
    assert_eq!(executed.transport_failures.len(), 1, "only the stalled voter's send fails");
    assert!(ports.recording.executed.contains(&ReplicaEffectKind::ArmHeartbeatTimer));
}
