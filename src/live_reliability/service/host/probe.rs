pub(in super::super) async fn answer(
    host: &mut super::super::runner::runtime::Host,
    request: &super::super::super::protocol::Request,
) -> super::super::super::protocol::Response {
    host.rebuild = advance(host.rebuild, is_rebuilding(&host.replica));
    match evaluate(host, request).await {
        Ok(value) => advised(
            super::super::super::protocol::response(request, super::super::super::protocol::Outcome::Ok, value, None),
            request,
            host.replica.state(),
            host.rebuild,
        ),
        Err(error) => super::super::super::protocol::uncertain(request, error.to_string()),
    }
}

async fn evaluate(
    host: &mut super::super::runner::runtime::Host,
    request: &super::super::super::protocol::Request,
) -> crate::failures::Result<serde_json::Value> {
    host.context.require_current("probe")?;
    let before =
        super::super::super::readiness::current::read(&host.context.authorization.root, &host.context.health_path)?;
    let Some(challenge) = request.probe.as_ref() else {
        return serde_json::to_value(super::super::super::authority::Challenge {
            nonce: [0; 32],
            node_id: host.replica.state().node_id.clone(),
            endpoint: host.admission.endpoint.to_string(),
            source_binding_ref: before.source_binding_ref,
            startup_ref: before.startup_ref,
            health_ref: before.health_ref,
        })
        .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()));
    };
    // r[impl molten.consensus.disk_loss_rebuild]
    if matches!(host.replica.state().rejoin, crate::fabric_consistency::raft::ReplicaRejoin::Rebuilding(_)) {
        return Err(crate::failures::Failure::invalid_harness(
            "readiness denied: this member is rebuilding its lost Raft state and cannot vote yet",
        ));
    }
    let is_target_mismatch =
        challenge.node_id != host.replica.state().node_id || challenge.endpoint != host.admission.endpoint.to_string();
    let is_ref_mismatch = challenge.source_binding_ref != before.source_binding_ref
        || challenge.startup_ref != before.startup_ref
        || challenge.health_ref != before.health_ref;
    if is_target_mismatch || is_ref_mismatch {
        return Err(crate::failures::Failure::invalid_harness(
            "readiness challenge differs from rooted actual node state",
        ));
    }
    let mut currentness = request.clone();
    currentness.phase = super::super::super::protocol::Phase::Recover;
    currentness.probe = None;
    // A follower asks the observed leader for authenticated quorum-currentness evidence;
    // unsigned probe requests cannot be transformed into authenticated workload calls.
    let response = if host.replica.state().role == crate::fabric_consistency::raft::ReplicaRole::Leader {
        super::recovery::recover(host, &currentness).await
    } else {
        super::leader::forward_probe(host, request).await
    };
    if response.outcome != super::super::super::protocol::Outcome::Ok {
        return Err(crate::failures::Failure::invalid_harness("readiness public quorum probe unavailable"));
    }
    let after =
        super::super::super::readiness::current::read(&host.context.authorization.root, &host.context.health_path)?;
    let is_binding_changed =
        before.source_binding_ref != after.source_binding_ref || before.startup_ref != after.startup_ref;
    let is_run_changed = before.health_ref != after.health_ref || before.run_ref != after.run_ref;
    if is_binding_changed || is_run_changed {
        return Err(crate::failures::Failure::invalid_harness("node state changed during readiness probe"));
    }
    debug_assert_eq!(before.run_ref, after.run_ref);
    debug_assert_eq!(challenge.node_id, host.replica.state().node_id);
    sign_verified(host, challenge)
}

fn sign_verified(
    host: &super::super::runner::runtime::Host,
    challenge: &super::super::super::authority::Challenge,
) -> crate::failures::Result<serde_json::Value> {
    host.context.authorization.grant.verify_current(&host.context.authorization.root)?;
    super::super::operator::control::check_bootstrap(&host.context.authorization)?;
    let bootstrap_ref = super::super::operator::control::bootstrap_ref(&host.context.authorization.root)?;
    let state = host.replica.state();
    let signed = super::super::super::authority::sign_probe(
        &super::super::super::authority::load_probe_key(
            &host.context.authorization.root,
            &host.context.authorization.grant,
        )?,
        &host.context.authorization.grant,
        challenge,
        super::super::super::authority::ProbeState {
            grant_ref: host.context.authorization.grant.grant_ref().into(),
            generation: state.profile.service_generation,
            group_ref: state.profile.group_binding_ref.clone(),
            membership_ref: state.membership.membership_ref.clone(),
            transport_session_ref: host.context.authorization.grant.grant().transport_session_ref.clone(),
            bootstrap_ref,
            ready: true,
        },
    )?;
    host.context.authorization.grant.verify_current(&host.context.authorization.root)?;
    debug_assert!(!signed.signature.is_empty());
    debug_assert!(signed.state.ready);
    serde_json::to_value(signed).map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))
}

/// An unchallenged probe also reports this node's Raft term, which a client signs as a write's
/// fence term, the leader it observes, which the campaign driver gates readiness on, and its
/// process's rebuild of lost Raft state, which the driver observes a disk loss through. These
/// answers are advisory and unsigned: the executing leader enforces the fence, and evidence rests
/// on the signed readiness probe. A challenged probe carries none of them.
// r[impl molten.consensus.reliability_probe_leader]
// r[impl molten.consensus.reliability_probe_rebuild]
pub(in super::super) fn advised(
    mut response: super::super::super::protocol::Response,
    request: &super::super::super::protocol::Request,
    state: &crate::fabric_consistency::raft::ReplicaState,
    rebuild: Option<super::super::super::protocol::RebuildStatus>,
) -> super::super::super::protocol::Response {
    if request.probe.is_none() {
        response.fence_term = Some(state.current_term);
        response.leader_id = state.leader_id.clone();
        response.rebuild = rebuild;
    }
    response
}

/// The aggregate-health status of a replica rebuilding Raft state it lost
/// (`recover-single-member-disk-loss`).
const REBUILDING: &str = "rebuilding";

/// Whether `replica` is rebuilding lost Raft state now; `None` when its health cannot be read.
pub(in super::super) fn is_rebuilding(
    replica: &crate::fabric_consistency::raft::ScopedLiveReplica<super::super::setup::launch::Ports>,
) -> Option<bool> {
    replica.aggregate_health_evidence().ok().map(|health| health.status == REBUILDING)
}

/// The rebuild a host's probes report after one observation: `rebuilding` while its replica
/// rebuilds, then `rebuilt` for the rest of the process, so a rebuild that ended before the first
/// probe still reads `rebuilt`; none for a process that never rebuilt. An unreadable health keeps
/// the previous status.
// r[impl molten.consensus.reliability_probe_rebuild]
pub(in super::super) const fn advance(
    previous: Option<super::super::super::protocol::RebuildStatus>,
    is_rebuilding: Option<bool>,
) -> Option<super::super::super::protocol::RebuildStatus> {
    match (is_rebuilding, previous) {
        (Some(true), _) => Some(super::super::super::protocol::RebuildStatus::Rebuilding),
        (Some(false), Some(_)) => Some(super::super::super::protocol::RebuildStatus::Rebuilt),
        (Some(false), None) => None,
        (None, previous) => previous,
    }
}
