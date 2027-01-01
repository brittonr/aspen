//! Pending linearizable reads whose probes were lost: each leader heartbeat probes them again,
//! within the step's effect bound, until a quorum acknowledges. The five-voter case, where only
//! the voters that have not acknowledged are probed again, is in `quintet.rs`.

use super::*;

fn apply(state: &ReplicaState, event: ReplicaEvent) -> ReplicaTransition {
    apply_replica_event(state, event).expect("admitted transition")
}

fn read(state: &ReplicaState, request_ref: &str) -> ReplicaTransition {
    apply(state, ReplicaEvent::Read {
        request_ref: request_ref.to_owned(),
        mode: ReadMode::Linearizable,
    })
}

/// Every `ReadProbe` a transition sends, as (recipient, request ref), in effect order.
fn read_probes(transition: &ReplicaTransition) -> Vec<(String, String)> {
    transition
        .effects
        .iter()
        .filter_map(|effect| match effect {
            ReplicaEffect::Send { envelope } => match &envelope.message {
                Message::ReadProbe { request_ref, .. } => Some((envelope.to.clone(), request_ref.clone())),
                Message::RecoveryQuery { .. }
                | Message::RecoveryReport { .. }
                | Message::RequestVote { .. }
                | Message::VoteResponse { .. }
                | Message::PreVote { .. }
                | Message::PreVoteResponse { .. }
                | Message::AppendEntries { .. }
                | Message::AppendResponse { .. }
                | Message::ReadAcknowledgement { .. }
                | Message::InstallSnapshot { .. }
                | Message::SnapshotResponse { .. }
                | Message::RebuildRequired { .. }
                | Message::TimeoutNow { .. } => None,
            },
            ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. }
            | ReplicaEffect::ArmElectionTimer { .. }
            | ReplicaEffect::ArmHeartbeatTimer
            | ReplicaEffect::RestoreApplicationSnapshot { .. }
            | ReplicaEffect::ApplyCommitted { .. }
            | ReplicaEffect::ProposalOutcome { .. }
            | ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. } => None,
        })
        .collect()
}

fn read_probe_to(transition: &ReplicaTransition, recipient: &str) -> ReplicaMessageEnvelope {
    transition
        .effects
        .iter()
        .find_map(|effect| match effect {
            ReplicaEffect::Send { envelope }
                if envelope.to == recipient && matches!(envelope.message, Message::ReadProbe { .. }) =>
            {
                Some(envelope.clone())
            }
            ReplicaEffect::Send { .. }
            | ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. }
            | ReplicaEffect::ArmElectionTimer { .. }
            | ReplicaEffect::ArmHeartbeatTimer
            | ReplicaEffect::RestoreApplicationSnapshot { .. }
            | ReplicaEffect::ApplyCommitted { .. }
            | ReplicaEffect::ProposalOutcome { .. }
            | ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. } => None,
        })
        .expect("sent ReadProbe")
}

fn read_disposition(transition: &ReplicaTransition, request_ref: &str) -> Option<ReadDisposition> {
    transition.effects.iter().find_map(|effect| match effect {
        ReplicaEffect::ReadOutcome {
            request_ref: outcome_ref,
            disposition,
            ..
        } if outcome_ref == request_ref => Some(*disposition),
        ReplicaEffect::ReadOutcome { .. }
        | ReplicaEffect::PersistHardState { .. }
        | ReplicaEffect::PersistRebuildMarker { .. }
        | ReplicaEffect::PersistEntries { .. }
        | ReplicaEffect::FlushLog { .. }
        | ReplicaEffect::PersistCommit { .. }
        | ReplicaEffect::PersistSnapshot { .. }
        | ReplicaEffect::Send { .. }
        | ReplicaEffect::ArmElectionTimer { .. }
        | ReplicaEffect::ArmHeartbeatTimer
        | ReplicaEffect::RestoreApplicationSnapshot { .. }
        | ReplicaEffect::ApplyCommitted { .. }
        | ReplicaEffect::ProposalOutcome { .. }
        | ReplicaEffect::LifecycleChanged { .. } => None,
    })
}

// r[verify molten.consensus.raft_pending_read_reprobe]
#[test]
fn a_heartbeat_reprobes_a_read_whose_probes_were_lost_until_it_completes() {
    // The VM wedge: node A led while B and C were down, so the probes of a readiness read went
    // nowhere, and B and C came back as its followers without a new term.
    let leader = support::committed_leader();
    let read_ref = support::test_ref("lost-probe-read");
    let started = read(&leader, &read_ref);
    let lost = started.next;
    assert_eq!(
        read_disposition(&read(&lost, &read_ref), &read_ref),
        Some(ReadDisposition::Retryable),
        "a pending ref is refused as retryable"
    );

    let heartbeat = apply(&lost, ReplicaEvent::HeartbeatTimeout);
    assert_eq!(read_probes(&heartbeat), [
        (support::NODE_B.to_owned(), read_ref.clone()),
        (support::NODE_C.to_owned(), read_ref.clone()),
    ]);
    assert!(matches!(heartbeat.effects.last(), Some(ReplicaEffect::ArmHeartbeatTimer)));
    assert!(heartbeat.effects.len() <= lost.profile.max_effects_per_step);

    let follower = support::started_state(support::NODE_C);
    let acknowledged = apply(&follower, ReplicaEvent::Message {
        envelope: read_probe_to(&heartbeat, support::NODE_C),
    });
    let served = apply(&heartbeat.next, ReplicaEvent::Message {
        envelope: support::sent_envelope_to(&acknowledged, support::NODE_A),
    });
    assert_eq!(read_disposition(&served, &read_ref), Some(ReadDisposition::Current));
    assert!(served.next.pending_reads.is_empty());

    // The ref is free again: a new read with it starts and probes instead of being refused.
    let again = read(&served.next, &read_ref);
    assert_eq!(read_disposition(&again, &read_ref), None);
    assert_eq!(read_probes(&again).len(), 2);
    let quiet = apply(&served.next, ReplicaEvent::HeartbeatTimeout);
    assert!(read_probes(&quiet).is_empty(), "a heartbeat with no pending read sends no probe");
}

// r[verify molten.consensus.raft_pending_read_reprobe]
#[test]
fn heartbeat_reprobes_take_only_the_effects_the_step_bound_leaves() {
    let mut state = support::committed_leader();
    // The three-voter minimum: two appends and the heartbeat timer leave three effects.
    state.profile.max_effects_per_step = crate::admission::MINIMUM_LIVE_REPLICA_STEP_EFFECTS;
    let mut refs: Vec<String> = ["bounded-read-1", "bounded-read-2", "bounded-read-3"].map(support::test_ref).to_vec();
    for request_ref in &refs {
        state = read(&state, request_ref).next;
    }
    let heartbeat = apply(&state, ReplicaEvent::HeartbeatTimeout);
    assert_eq!(heartbeat.effects.len(), state.profile.max_effects_per_step);
    refs.sort();
    assert_eq!(read_probes(&heartbeat), [
        (support::NODE_B.to_owned(), refs[0].clone()),
        (support::NODE_C.to_owned(), refs[0].clone()),
        (support::NODE_B.to_owned(), refs[1].clone()),
    ]);
    assert!(matches!(heartbeat.effects.last(), Some(ReplicaEffect::ArmHeartbeatTimer)));
}
