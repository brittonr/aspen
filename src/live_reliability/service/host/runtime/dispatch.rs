pub(super) fn admit(
    host: &super::Host,
    request: &super::super::super::super::protocol::Request,
) -> std::result::Result<(), String> {
    super::admit_scope(&host.admission, request, host.replica.ports().application.handler().object_key())?;
    host.context.require_current("serve").map_err(|error| error.to_string())?;
    host.context.authorization.request(request).map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) async fn execute(
    host: &mut super::Host,
    request: &super::super::super::super::protocol::Request,
) -> super::super::super::super::protocol::Response {
    if request.phase == super::super::super::super::protocol::Phase::Teardown {
        return super::success(request, serde_json::Value::Null);
    }
    if request.phase == super::super::super::super::protocol::Phase::Probe {
        return super::super::probe::answer(host, request).await;
    }
    if host.replica.state().role != crate::fabric_consistency::raft::ReplicaRole::Leader {
        return forward(host, request).await;
    }
    if request.phase == super::super::super::super::protocol::Phase::Recover {
        return super::super::recovery::recover(host, request).await;
    }
    if request.phase == super::super::super::super::protocol::Phase::Setup {
        // Readiness uses the same quorum-current public read as normal operations.
        return host.perform(request, false).await;
    }
    let is_write = request.operation.as_ref().and_then(|value| value.get("function")).and_then(|value| value.as_str())
        == Some("write");
    debug_assert_eq!(host.replica.state().role, crate::fabric_consistency::raft::ReplicaRole::Leader);
    debug_assert!(matches!(
        request.phase,
        super::super::super::super::protocol::Phase::Invoke | super::super::super::super::protocol::Phase::FinalRead
    ));
    host.perform(request, is_write).await
}

async fn forward(
    host: &mut super::Host,
    request: &super::super::super::super::protocol::Request,
) -> super::super::super::super::protocol::Response {
    match super::leader_route(&host.admission, host.replica.state().leader_id.as_deref(), request) {
        Ok(endpoint) => super::super::forwarding::exchange_at(host, request, endpoint).await,
        Err(denial) => *denial,
    }
}

pub(in super::super::super) async fn apply(
    host: &mut super::Host,
    event: crate::fabric_consistency::raft::ReplicaEvent,
) -> crate::failures::Result<()> {
    host.context.require_current("serve")?;
    let outcome = host.replica.handle_event(event).await;
    host.fail_stop.settle(outcome)?;
    snapshot_if_due(host).await
}

/// Snapshot with the registry's state ref once the retained applied entries reach the profile's
/// threshold, so the log keeps room for new proposals. A denied or failed snapshot latches the
/// same fail-stop as any other failed replica effect.
// r[impl molten.consensus.snapshot_threshold]
pub(super) async fn snapshot_if_due(host: &mut super::Host) -> crate::failures::Result<()> {
    if !crate::fabric_consistency::raft::is_snapshot_due(host.replica.state()) {
        return Ok(());
    }
    let application_state_ref = host.replica.ports().application.handler().state_ref()?;
    let outcome = host
        .replica
        .handle_event(crate::fabric_consistency::raft::ReplicaEvent::CreateSnapshot { application_state_ref })
        .await;
    host.fail_stop.settle(outcome).map_err(|failure| host.fail_stop.latch(failure))
}
