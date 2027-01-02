//! The live-cluster node's Tokio Raft timers: the admitted live time profile, the loopback or
//! explicit tick and election bounds, and the inbox they deliver to.

use super::*;

/// The admitted live time profile every live-cluster node's timers run under.
pub(super) fn timer_profile() -> crate::fabric_time::AdmittedTimeProfile {
    crate::fabric_time::tests::live_profile().profile
}

pub(super) fn time_for(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    time_profile: crate::fabric_time::AdmittedTimeProfile,
    entropy_binding_ref: String,
    explicit: Option<&ExplicitNodeTransport>,
) -> crate::failures::Result<(
    TokioReplicaPort<crate::fabric_time::OperatingSystemEntropySource>,
    tokio::sync::mpsc::Receiver<ReplicaEvent>,
)> {
    // The replica inbox is the time profile's scheduler queue: its admitted depth bounds undrained
    // timer events. At most one election and one heartbeat timer task is armed per port; a full
    // inbox parks the timer task, so events are delayed, never dropped.
    let queue_depth = usize::try_from(time_profile.max_scheduler_queue_depth)
        .ok()
        .filter(|depth| *depth > 0)
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("live Raft inbox needs a positive admitted queue depth")
        })?;
    let (sender, receiver) = tokio::sync::mpsc::channel(queue_depth);
    let config = time_config(group, node_id, time_profile, entropy_binding_ref, explicit);
    Ok((TokioReplicaPort::new_operating_system(config, sender)?, receiver))
}

/// The deterministic loopback cluster's ten-second tick and election bounds, or an explicit cohort
/// member's own tick and election bounds.
pub(super) fn time_config(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    profile: crate::fabric_time::AdmittedTimeProfile,
    entropy_binding_ref: String,
    explicit: Option<&ExplicitNodeTransport>,
) -> TokioReplicaConfig {
    let (tick_duration, (election_min_ticks, election_max_ticks)) = explicit.map_or(
        (
            std::time::Duration::from_secs(LIVE_TICK_SECONDS),
            (LIVE_ELECTION_MIN_TICKS, LIVE_ELECTION_MAX_TICKS),
        ),
        |explicit| (explicit.tick, explicit.election_ticks),
    );
    debug_assert!(!tick_duration.is_zero());
    debug_assert!(election_max_ticks >= election_min_ticks);
    TokioReplicaConfig {
        profile,
        generation: group.service_generation,
        service_id: format!("{}-{node_id}", group.service_id),
        capability_ref: crate::fabric_consistency::raft::tests::test_ref(&format!(
            "live-cluster-{node_id}-time-capability"
        )),
        entropy_binding_ref,
        tick_duration,
        heartbeat_ticks: LIVE_HEARTBEAT_TICKS,
        election_min_ticks,
        election_max_ticks,
    }
}

pub(super) fn transport_for(
    node_id: &str,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    protocol_ref: String,
    explicit: Option<&ExplicitNodeTransport>,
) -> crate::failures::Result<(ReplicaTransportPort, String)> {
    let client_input = |endpoint: &crate::fabric_transport::Endpoint| match explicit {
        Some(explicit) => crate::fabric_transport::cross_process::tests::client_input_with(
            endpoint.clone(),
            explicit.capability.clone(),
            explicit.bind_addr,
        ),
        None => crate::fabric_transport::cross_process::tests::client_input_for(endpoint.clone(), node_id),
    };
    let peers = endpoints
        .iter()
        .filter(|(peer_id, _endpoint)| peer_id.as_str() != node_id)
        .map(|(peer_id, endpoint)| (peer_id.clone(), client_input(endpoint)))
        .collect::<std::collections::BTreeMap<_, _>>();
    let session_ref = peers
        .values()
        .next()
        .map(|input| input.session_ref.clone())
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live test node has no peers"))?;
    let send_timeout = explicit.map_or_else(super::timeout, |explicit| explicit.send_timeout);
    debug_assert!(!peers.is_empty());
    debug_assert!(!session_ref.is_empty());
    Ok((ReplicaTransportPort::new(protocol_ref, peers, send_timeout)?, session_ref))
}
