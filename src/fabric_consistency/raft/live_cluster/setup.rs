#[path = "setup/explicit.rs"]
mod member;

pub(in crate::fabric_consistency::raft) use member::*;

use super::*;

/// A live node publishes at most one observation per client Propose/Read event plus one per
/// committed entry: 2 proposals + 2 reads + 2 committed entries = 6 in the bounded
/// live-cluster/live-process workflows, which never drain.
const LIVE_CONTROL_OBSERVATION_CAPACITY: usize = 32;
/// The live Raft port never compacts its durable log, and the executor brackets every durable
/// transition with recovery-intent hard-state records, so one node's store holds every record of
/// a whole fresh-plus-recovery run (the three-process collaboration leader fills 32 records in
/// its fresh phase alone).
const LIVE_DURABLE_LOG_RECORDS: u64 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeStartupMode {
    Fresh,
    Recover,
}

struct NodeStart<'a> {
    workspace: Option<crate::test_support::ProcessWorkspace>,
    mode: NodeStartupMode,
    explicit: Option<&'a ExplicitNodeTransport>,
}

impl NodeStart<'_> {
    const fn at_root(mode: NodeStartupMode) -> Self {
        Self {
            workspace: None,
            mode,
            explicit: None,
        }
    }
}

pub(in crate::fabric_consistency::raft) async fn build_node(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    listener: crate::fabric_transport::Listener,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
) -> crate::error::Result<Node> {
    let root = crate::test_support::process_workspace(&format!("live-cluster-{node_id}"))?;
    let start = NodeStart {
        workspace: Some(root.clone()),
        ..NodeStart::at_root(NodeStartupMode::Fresh)
    };
    build_node_with_root(group, node_id, listener, endpoints, &root, start).await
}

pub(in crate::fabric_consistency::raft) async fn build_node_at_root(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    listener: crate::fabric_transport::Listener,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    durability_root: &std::path::Path,
) -> crate::error::Result<Node> {
    let start = NodeStart::at_root(NodeStartupMode::Fresh);
    build_node_with_root(group, node_id, listener, endpoints, durability_root, start).await
}

pub(in crate::fabric_consistency::raft) async fn recover_node_at_root(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    listener: crate::fabric_transport::Listener,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    durability_root: &std::path::Path,
) -> crate::error::Result<Node> {
    let start = NodeStart::at_root(NodeStartupMode::Recover);
    build_node_with_root(group, node_id, listener, endpoints, durability_root, start).await
}

async fn build_node_with_root(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    listener: crate::fabric_transport::Listener,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    durability_root: &std::path::Path,
    start: NodeStart<'_>,
) -> crate::error::Result<Node> {
    let startup_mode = start.mode;
    let protocol_ref = super::super::tests::test_ref("live-cluster-protocol");
    let timer = crate::fabric_time::tests::live_profile().profile;
    let timer_profile_ref = timer.profile_ref.clone();
    let entropy_profile_ref = super::super::tests::test_ref("live-cluster-entropy");
    let supervision_ref = super::super::tests::test_ref("live-cluster-supervision");
    let durable_log_ref = super::super::tests::test_ref(&format!("live-cluster-{node_id}-log"));
    let snapshot_store_ref = super::super::tests::test_ref(&format!("live-cluster-{node_id}-snapshots"));
    let fabric_binding_refs = (0..LIVE_FABRIC_BINDING_COUNT)
        .map(|index| super::super::tests::test_ref(&format!("live-cluster-fabric-binding-{index}")))
        .collect::<Vec<_>>();
    let mut state = super::super::tests::started_state(group, node_id);
    super::plan::bind_state_profile(
        &mut state,
        &protocol_ref,
        &durable_log_ref,
        &snapshot_store_ref,
        &timer_profile_ref,
        &entropy_profile_ref,
        &supervision_ref,
    );
    let identity = super::plan::runtime_identity(group, &state, fabric_binding_refs.clone());
    let mut plan = super::plan::startup(group, state, fabric_binding_refs);
    let (transport, session_ref) = transport_for(node_id, endpoints, protocol_ref, start.explicit)?;
    let mut durability = durability_for_root(node_id, durable_log_ref, snapshot_store_ref, durability_root)?;
    let recovery_ref = if startup_mode == NodeStartupMode::Recover {
        durability = durability.reconcile_repaired_storage()?;
        let recovery = durability.plan_recovery(plan)?;
        plan = recovery.start_plan;
        Some(recovery.recovery_ref)
    } else {
        None
    };
    let (time, inbox) = time_for(group, node_id, timer, entropy_profile_ref, start.explicit)?;
    let application = application_for(group, durability_root, startup_mode)?;
    let (control, control_receiver) = control_for(group, supervision_ref)?;
    let adapters = ReplicaAdapterSet {
        durability,
        transport,
        time,
        application,
        control,
    };
    let ports = assemble_scoped_concrete_replica(identity, adapters)?;
    let service = ScopedLiveReplica::start(plan, ports, inbox).await?;
    Ok(Node {
        service,
        listener: Some(listener),
        session_ref,
        recovery_ref,
        _workspace: start.workspace,
        _control_receiver: control_receiver,
    })
}

fn transport_for(
    node_id: &str,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    protocol_ref: String,
    explicit: Option<&ExplicitNodeTransport>,
) -> crate::error::Result<(ReplicaTransportPort, String)> {
    // Each node dials as its own admitted peer (the deterministic test peer, or the explicit cohort
    // member's own dialing key), so listeners bind its envelopes to `node_id`.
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
        .ok_or_else(|| crate::error::Failure::invalid_harness("live test node has no peers"))?;
    let send_timeout = explicit.map_or_else(timeout, |explicit| explicit.send_timeout);
    Ok((ReplicaTransportPort::new(protocol_ref, peers, send_timeout)?, session_ref))
}

fn durability_for_root(
    node_id: &str,
    durable_log_ref: String,
    snapshot_store_ref: String,
    root: &std::path::Path,
) -> crate::error::Result<RedbReplicaPort> {
    let mut profile =
        crate::fabric_durability::tests::profile(crate::fabric_durability::DurableAdapterKind::LiveRedb).profile;
    profile.max_log_records = LIVE_DURABLE_LOG_RECORDS;
    let profile = crate::fabric_durability::durable_profile(&profile)?;
    let mut namespace = crate::fabric_durability::tests::descriptor();
    namespace.adapter_id = format!("live-cluster-{node_id}-adapter");
    namespace.namespace_id = format!("live-cluster-{node_id}-namespace");
    namespace.atomicity_domain.adapter_id.clone_from(&namespace.adapter_id);
    namespace.atomicity_domain.namespace_id.clone_from(&namespace.namespace_id);
    let adapter = crate::fabric_durability::RedbDurableStateAdapter::open(root, profile, namespace)?;
    RedbReplicaPort::new(adapter, durable_log_ref, snapshot_store_ref)
}

/// The deterministic loopback cluster's ten-second tick and election bounds, or an explicit cohort
/// member's own tick and election bounds.
fn time_for(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    time_profile: crate::fabric_time::AdmittedTimeProfile,
    entropy_binding_ref: String,
    explicit: Option<&ExplicitNodeTransport>,
) -> crate::error::Result<(
    TokioReplicaPort<crate::fabric_time::OperatingSystemEntropySource>,
    tokio::sync::mpsc::Receiver<ReplicaEvent>,
)> {
    let (tick_duration, (election_min_ticks, election_max_ticks)) = explicit.map_or(
        (
            std::time::Duration::from_secs(LIVE_TICK_SECONDS),
            (LIVE_ELECTION_MIN_TICKS, LIVE_ELECTION_MAX_TICKS),
        ),
        |explicit| (explicit.tick, explicit.election_ticks),
    );
    // The replica inbox is the time profile's scheduler queue: its admitted depth bounds undrained
    // timer events. At most one election and one heartbeat timer task is armed per port; a full
    // inbox parks the timer task, so events are delayed, never dropped.
    let capacity = usize::try_from(time_profile.max_scheduler_queue_depth)
        .ok()
        .filter(|capacity| *capacity > 0)
        .ok_or_else(|| {
            crate::error::Failure::invalid_harness("live Raft inbox needs a positive admitted queue depth")
        })?;
    let (sender, receiver) = tokio::sync::mpsc::channel(capacity);
    let config = TokioReplicaConfig {
        profile: time_profile,
        generation: group.service_generation,
        service_id: format!("{}-{node_id}", group.service_id),
        capability_ref: super::super::tests::test_ref(&format!("live-cluster-{node_id}-time-capability")),
        entropy_binding_ref,
        tick_duration,
        heartbeat_ticks: LIVE_HEARTBEAT_TICKS,
        election_min_ticks,
        election_max_ticks,
    };
    Ok((TokioReplicaPort::new_operating_system(config, sender)?, receiver))
}

fn application_for(
    group: &crate::fabric_consistency::Group,
    durability_root: &std::path::Path,
    startup_mode: NodeStartupMode,
) -> crate::error::Result<AdmittedReplicaPort<ApplicationHandler>> {
    let mut handler = ApplicationHandler::default();
    let schema = if group.extension_id == crate::collaboration_scope::EXTENSION_ID {
        let values_root = durability_root
            .parent()
            .ok_or_else(|| crate::error::Failure::invalid_harness("collaboration fixture values root missing"))?
            .join("collaboration-values");
        let store_root = durability_root.join("collaboration");
        handler.collaboration = Some(match startup_mode {
            NodeStartupMode::Fresh => {
                crate::collaboration_scope::fixtures::open_application(&store_root, &values_root)?
            }
            NodeStartupMode::Recover => {
                crate::collaboration_scope::fixtures::recover_application(&store_root, &values_root)?
            }
        });
        crate::collaboration_scope::command_schema_ref()?
    } else {
        super::super::tests::test_ref("live-cluster-command-schema")
    };
    AdmittedReplicaPort::new(
        ServiceReplicaConfig {
            group_binding_ref: group.binding_ref.clone(),
            application_manifest_ref: group.application_manifest_ref.clone(),
            handler_ref: super::super::tests::test_ref("live-cluster-application-handler"),
            command_schema_refs: std::collections::BTreeSet::from([schema]),
            initial_applied_index: INITIAL_COMMIT_INDEX,
        },
        handler,
    )
}

fn control_for(
    group: &crate::fabric_consistency::Group,
    supervision_ref: String,
) -> crate::error::Result<(ChannelReplicaPort, tokio::sync::mpsc::Receiver<ReplicaObservation>)> {
    let (sender, receiver) = tokio::sync::mpsc::channel(LIVE_CONTROL_OBSERVATION_CAPACITY);
    let port = ChannelReplicaPort::new(
        ReplicaConfig {
            service_id: group.service_id.clone(),
            service_generation: group.service_generation,
            supervision_ref,
        },
        sender,
    )?;
    Ok((port, receiver))
}

/// Close a node for the in-process suites, where any cleanup failure is a test failure.
pub(in crate::fabric_consistency::raft) async fn close_node(node: Node) {
    try_close_node(node).await.expect("live listener cleanup");
}

/// Close a node and return its listener cleanup; a missing listener or failed drain is an error.
pub(in crate::fabric_consistency::raft) async fn try_close_node(
    node: Node,
) -> crate::error::Result<crate::fabric_transport::ListenerCleanup> {
    let Node {
        service,
        listener,
        session_ref: _,
        recovery_ref: _,
        _workspace: _,
        _control_receiver: _,
    } = node;
    drop(service);
    listener
        .ok_or_else(|| crate::error::Failure::invalid_harness("live node listener is absent"))?
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
}
