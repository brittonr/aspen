use super::super::*;

pub(in super::super) struct ObservedApply {
    pub node_id: String,
    pub request_ref: String,
    pub command_index: u64,
    pub receipt_ref: String,
    pub state_ref: String,
}

/// Replicate one command and retain each replica's actual apply receipt and state ref.
pub(in super::super) async fn replicate_request_observed(
    node_a: &mut Node,
    node_b: &mut Node,
    node_c: &mut Node,
    request_ref: &str,
    command_ref: &str,
    command_schema_ref: &str,
) -> crate::failures::Result<Vec<ObservedApply>> {
    let session_b = node_b.session_ref.clone();
    let session_c = node_c.session_ref.clone();
    let proposal = node_a.service.handle_event(ReplicaEvent::Propose {
        request_ref: request_ref.to_string(),
        command_ref: command_ref.to_string(),
        command_schema_ref: command_schema_ref.to_string(),
    });
    let receive_b = receive_replica_event(&mut node_b.listener, &session_b, timeout());
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (proposal, append_b, append_c) = tokio::join!(proposal, receive_b, receive_c);
    super::require_applied(proposal)?;
    let append_b = append_b?;
    let _append_c = append_c?;

    let session_a = node_a.session_ref.clone();
    let follower_append = node_b.service.handle_event(append_b.event);
    let receive_a = receive_replica_event(&mut node_a.listener, &session_a, timeout());
    let (follower_append, append_response) = tokio::join!(follower_append, receive_a);
    let append_b_transition = super::require_applied_transition(follower_append)?;
    let append_a_transition =
        super::require_applied_transition(node_a.service.handle_event(append_response?.event).await)?;

    let session_b = node_b.session_ref.clone();
    let session_c = node_c.session_ref.clone();
    let heartbeat = node_a.service.handle_event(ReplicaEvent::HeartbeatTimeout);
    let receive_b = receive_replica_event(&mut node_b.listener, &session_b, timeout());
    let receive_c = receive_replica_event(&mut node_c.listener, &session_c, timeout());
    let (heartbeat, commit_b, commit_c) = tokio::join!(heartbeat, receive_b, receive_c);
    let heartbeat_a = super::require_applied_transition(heartbeat)?;
    let commit_b = commit_b?;
    let _commit_c = commit_c?;

    let session_a = node_a.session_ref.clone();
    let follower_commit_b = node_b.service.handle_event(commit_b.event);
    let receive_a = receive_replica_event(&mut node_a.listener, &session_a, timeout());
    let (follower_commit_b, response) = tokio::join!(follower_commit_b, receive_a);
    let applied_b = super::require_applied_transition(follower_commit_b)?;
    let applied_a = super::require_applied_transition(node_a.service.handle_event(response?.event).await)?;

    let mut observations_a = append_a_transition.observations;
    observations_a.extend(heartbeat_a.observations);
    observations_a.extend(applied_a.observations);
    let mut observations_b = append_b_transition.observations;
    observations_b.extend(applied_b.observations);

    Ok(vec![
        observed(node_a, "node-a", request_ref, &applied_a.next, &observations_a)?,
        observed(node_b, "node-b", request_ref, &applied_b.next, &observations_b)?,
    ])
}

/// One replica's apply of `request_ref`, indexed by its 1-based position in the commands the
/// application applied: an elected leader's no-op takes a Raft log index but never reaches the
/// application as a command.
fn observed(
    node: &Node,
    node_id: &str,
    request_ref: &str,
    next: &ReplicaState,
    observations: &[ReplicaEffectObservation],
) -> crate::failures::Result<ObservedApply> {
    if !next.log.iter().any(|entry| entry.request_ref == request_ref && !entry.is_leader_noop()) {
        return Err(crate::failures::Failure::invalid_harness("committed request entry is missing"));
    }
    let handler = node.service.ports().application.handler();
    let command_index = handler
        .applied_request_refs
        .iter()
        .position(|applied| applied == request_ref)
        .and_then(|position| u64::try_from(position).ok()?.checked_add(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("committed request was not applied"))?;
    let receipt_ref = observations
        .iter()
        .find(|observation| observation.kind == ReplicaEffectKind::ApplyCommitted)
        .map(|observation| observation.evidence_ref.clone())
        .ok_or_else(|| crate::failures::Failure::invalid_harness("application receipt observation is missing"))?;
    Ok(ObservedApply {
        node_id: node_id.to_string(),
        request_ref: request_ref.to_string(),
        command_index,
        receipt_ref,
        state_ref: handler.state_ref(),
    })
}
