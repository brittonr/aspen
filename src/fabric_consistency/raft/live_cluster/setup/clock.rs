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
    let capacity = usize::try_from(time_profile.max_scheduler_queue_depth)
        .ok()
        .filter(|capacity| *capacity > 0)
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("live Raft inbox needs a positive admitted queue depth")
        })?;
    let (sender, receiver) = tokio::sync::mpsc::channel(capacity);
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
