use super::*;

#[cfg(feature = "chaoscontrol-conformance")]
mod conformance;
mod propagation;

#[cfg(feature = "chaoscontrol-conformance")]
pub(super) use self::conformance::*;

/// Elect the first node with the second node's pre-vote and vote, without handling the initial
/// appends: the timeout opens a pre-vote round, and node B's grant starts the real election.
pub(super) async fn elect_node_a(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
) -> crate::failures::Result<()> {
    let timer_ref = node_a.service.state().active_election_timer_ref.clone();
    let pre_vote_b = broadcast_from_a(node_a, node_b, node_c, ReplicaEvent::ElectionTimeout { timer_ref }).await?;
    let grant = answer_from_b(node_a, node_b, pre_vote_b).await?;
    let vote_request_b = broadcast_from_a(node_a, node_b, node_c, grant.event).await?;
    let vote_response = answer_from_b(node_a, node_b, vote_request_b).await?;
    let _initial_append_b = broadcast_from_a(node_a, node_b, node_c, vote_response.event).await?;
    Ok(())
}

/// Handle `event` at node A and receive what it sends to both peers; return node B's message.
async fn broadcast_from_a(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    event: ReplicaEvent,
) -> crate::failures::Result<ReceivedReplicaEvent> {
    let session_b = node_b.session_ref.clone();
    let session_c = node_c.session_ref.clone();
    let handled = node_a.service.handle_event(event);
    let receive_b = receive_replica_event(&mut node_b.listener, &session_b, timeout());
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (handled, received_b, received_c) = tokio::join!(handled, receive_b, receive_c);
    require_applied(handled)?;
    let _received_c = received_c?;
    received_b
}

pub(super) async fn replicate_request(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    request_ref: &str,
) -> crate::failures::Result<()> {
    replicate_until_commit(node_a, node_b, node_c, request_ref).await?;
    propagation::notify_followers(node_a, node_b, node_c).await
}

/// Reach the leader's applied commit without notifying either follower of that commit.
pub(super) async fn replicate_until_commit(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    request_ref: &str,
) -> crate::failures::Result<ExecutedReplicaTransition> {
    let session_b = node_b.session_ref.clone();
    let session_c = node_c.session_ref.clone();
    let proposal = node_a.service.handle_event(ReplicaEvent::Propose {
        request_ref: request_ref.to_string(),
        command_ref: super::super::tests::test_ref("live-cluster-command"),
        command_schema_ref: super::super::tests::test_ref("live-cluster-command-schema"),
    });
    let receive_b = receive_replica_event(&mut node_b.listener, &session_b, timeout());
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (proposal, append_b, append_c) = tokio::join!(proposal, receive_b, receive_c);
    require_applied(proposal)?;
    let append_b = append_b?;
    let _append_c = append_c?;

    let session_a = node_a.session_ref.clone();
    let follower_append = node_b.service.handle_event(append_b.event);
    let receive_a = receive_replica_event(&mut node_a.listener, &session_a, timeout());
    let (follower_append, append_response) = tokio::join!(follower_append, receive_a);
    require_applied(follower_append)?;
    debug_assert!(!request_ref.is_empty());
    debug_assert!(!session_a.is_empty());
    require_applied_transition(node_a.service.handle_event(append_response?.event).await)
}

pub(super) async fn quorum_read(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    request_ref: &str,
) -> crate::failures::Result<()> {
    let (_, probe_b) = start_quorum_read(node_a, node_b, node_c, request_ref).await?;
    let response = answer_from_b(node_a, node_b, probe_b).await?;
    let outcome = node_a.service.handle_event(response.event).await;
    match outcome {
        ReplicaExecutionOutcome::Applied(applied)
            if applied.observations.iter().any(|observation| observation.kind == ReplicaEffectKind::ReadOutcome) =>
        {
            Ok(())
        }
        applied @ ReplicaExecutionOutcome::Applied(_) => Err(crate::failures::Failure::invalid_harness(format!(
            "live cluster quorum read produced no current outcome: {applied:?}"
        ))),
        other => require_applied(other),
    }
}

pub(super) async fn start_quorum_read(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    request_ref: &str,
) -> crate::failures::Result<(ExecutedReplicaTransition, ReceivedReplicaEvent)> {
    let session_b = node_b.session_ref.clone();
    let session_c = node_c.session_ref.clone();
    let read = node_a.service.handle_event(ReplicaEvent::Read {
        request_ref: request_ref.to_string(),
        mode: crate::fabric_consistency::ReadMode::Linearizable,
    });
    let receive_b = receive_replica_event(&mut node_b.listener, &session_b, timeout());
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (read, probe_b, probe_c) = tokio::join!(read, receive_b, receive_c);
    let started = require_applied_transition(read)?;
    let probe_b = probe_b?;
    let _probe_c = probe_c?;
    Ok((started, probe_b))
}

/// Handle what node B received from node A and receive node B's answer at node A.
pub(super) async fn answer_from_b(
    node_a: &mut Node,
    node_b: &mut Node,
    received_b: ReceivedReplicaEvent,
) -> crate::failures::Result<ReceivedReplicaEvent> {
    let session_a = node_a.session_ref.clone();
    let answer = node_b.service.handle_event(received_b.event);
    let receive_a = receive_replica_event(&mut node_a.listener, &session_a, timeout());
    let (answer, response) = tokio::join!(answer, receive_a);
    require_applied(answer)?;
    response
}

pub(super) async fn snapshot_catch_up(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    application_state_ref: &str,
) -> crate::failures::Result<()> {
    require_applied(
        node_a
            .service
            .handle_event(ReplicaEvent::CreateSnapshot {
                application_state_ref: application_state_ref.to_string(),
            })
            .await,
    )?;
    let session_b = node_b.session_ref.clone();
    let session_c = node_c.session_ref.clone();
    let heartbeat = node_a.service.handle_event(ReplicaEvent::HeartbeatTimeout);
    let receive_b = receive_replica_event(&mut node_b.listener, &session_b, timeout());
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (heartbeat, append_b, snapshot_c) = tokio::join!(heartbeat, receive_b, receive_c);
    require_applied(heartbeat)?;
    let _append_b = append_b?;
    let snapshot_c = snapshot_c?;
    assert!(matches!(&snapshot_c.event, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            message: Message::InstallSnapshot { .. },
            ..
        }
    }));

    let session_a = node_a.session_ref.clone();
    let install = node_c.service.handle_event(snapshot_c.event);
    let receive_a = receive_replica_event(&mut node_a.listener, &session_a, timeout());
    let (install, response) = tokio::join!(install, receive_a);
    require_applied(install)?;

    let session_c = node_c.session_ref.clone();
    let accept = node_a.service.handle_event(response?.event);
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (accept, suffix) = tokio::join!(accept, receive_c);
    require_applied(accept)?;
    let _suffix = suffix?;
    debug_assert!(!application_state_ref.is_empty());
    Ok(())
}

pub(super) fn require_applied_transition(
    outcome: ReplicaExecutionOutcome,
) -> crate::failures::Result<ExecutedReplicaTransition> {
    match outcome {
        ReplicaExecutionOutcome::Applied(applied) => Ok(applied),
        ReplicaExecutionOutcome::Denied { diagnostic, .. } => {
            Err(crate::failures::Failure::invalid_harness(format!("live cluster turn denied: {diagnostic}")))
        }
        ReplicaExecutionOutcome::Failed(failed) => Err(crate::failures::Failure::invalid_harness(format!(
            "live cluster effect {} failed: {}",
            failed.failed_kind.as_str(),
            failed.diagnostic
        ))),
    }
}

fn require_applied(outcome: ReplicaExecutionOutcome) -> crate::failures::Result<()> {
    require_applied_transition(outcome).map(|_applied| ())
}
