pub type Ports = crate::fabric_consistency::raft::ConcreteReplicaPortBundle<
    crate::fabric_time::OperatingSystemEntropySource,
    super::super::setup::registry::Catalog,
>;

/// Effect authority is supplied by the node owner, never manufactured from references.
/// Durable storage must already be opened through the caller's node-root capability.
pub struct Startup {
    pub group: crate::fabric_consistency::Group,
    pub node_id: String,
    pub membership: crate::fabric_consistency::raft::StaticMembership,
    pub profile: crate::fabric_consistency::raft::ReplicaProfile,
    pub bindings: Vec<PortBinding>,
    pub durability: crate::fabric_consistency::raft::RedbReplicaPort,
    pub transport: crate::fabric_consistency::raft::ReplicaTransportPort,
    pub listener: crate::fabric_transport::Listener,
    pub ingress: crate::fabric_consistency::raft::ReplicaIngressConfig,
    pub timer: crate::fabric_consistency::raft::TokioReplicaConfig,
    pub registry: super::super::setup::registry::Catalog,
    pub handler_ref: String,
    pub host: super::super::runner::runtime::HostAdmission,
    pub is_recovery: bool,
    pub source_gate: crate::kernel::ValidatedNodeSourceGate,
    pub authorization: super::super::operator::access::Authorization,
    pub health_path: String,
    pub peer_probes: std::collections::BTreeMap<String, super::super::runner::leader::PeerProbe>,
    pub transport_registration: crate::fabric_transport::IrohAdapter,
    /// The production admission this start pinned for its declared environment, if it selects one.
    pub production: Option<crate::fabric_consistency::raft::source::PinnedProductionAdmission>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortBinding {
    pub port_id: String,
    pub version: String,
    pub implementation_profile: String,
    pub binding_ref: String,
}

pub async fn start(input: Startup) -> crate::failures::Result<super::super::runner::runtime::Host> {
    input.host.validate()?;
    input.authorization.validate_start(&input)?;
    super::super::setup::snapshot::admit(
        &input.profile,
        input.listener.handoff().descriptor.resources.max_frame_bytes,
    )?;
    let native = super::super::super::readiness::current::read(&input.authorization.root, &input.health_path)?;
    let instance_ref = super::super::operator::control::instance_ref(&input.authorization.grant)?;
    admit_cohort(&input)?;
    let mut plan =
        crate::fabric_consistency::raft::plan_live_replica_start(crate::fabric_consistency::raft::ReplicaStartInput {
            group: input.group.clone(),
            node_id: input.node_id,
            membership: input.membership,
            profile: input.profile,
            port_bindings: replica_bindings(input.bindings),
        })?;
    admit_production(&mut plan, input.production.as_ref())?;
    let mut durability = input.durability.reconcile_repaired_storage()?;
    plan = plan_start(&mut durability, plan, input.production.as_ref())?;
    let (ports, channels) = build_ports(&input.group, &plan, durability, PortInputs {
        transport: input.transport,
        timer: input.timer,
        handler_ref: input.handler_ref,
        registry: input.registry,
    })?;
    let (_unused_sender, unused_inbox) = tokio::sync::mpsc::channel(1);
    let replica = crate::fabric_consistency::raft::ScopedLiveReplica::start(plan, ports, unused_inbox).await?;
    let ingress = crate::fabric_consistency::raft::ReplicaIngressPump::spawn(input.listener, input.ingress)?;
    debug_assert!(!instance_ref.is_empty());
    debug_assert!(!native.run_ref.is_empty());
    Ok(super::super::runner::runtime::Host::new(
        input.host,
        replica,
        ingress,
        channels,
        super::super::runner::session::Context {
            authorization: input.authorization,
            source_gate: input.source_gate,
            health_path: input.health_path,
            instance_ref,
            native_run_ref: native.run_ref,
            native_startup_ref: native.startup_ref,
            peer_probes: input.peer_probes,
            source_trust_ref: native.source_trust_ref,
            transport_registration: input.transport_registration,
            is_production_pinned: input.production.is_some(),
        },
    ))
}

struct PortInputs {
    transport: crate::fabric_consistency::raft::ReplicaTransportPort,
    timer: crate::fabric_consistency::raft::TokioReplicaConfig,
    handler_ref: String,
    registry: super::super::setup::registry::Catalog,
}

type RuntimeChannels = (
    tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaEvent>,
    tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaObservation>,
);

fn build_ports(
    group: &crate::fabric_consistency::Group,
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
    durability: crate::fabric_consistency::raft::RedbReplicaPort,
    inputs: PortInputs,
) -> crate::failures::Result<(Ports, RuntimeChannels)> {
    let identity = identity(group, plan);
    let queue_depth = usize::try_from(inputs.timer.profile.max_scheduler_queue_depth)
        .ok()
        .filter(|depth| (1..=256).contains(depth))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("registry timer queue must be bounded to 1..256"))?;
    let (sender, inbox) = tokio::sync::mpsc::channel(queue_depth);
    let time = crate::fabric_consistency::raft::TokioReplicaPort::new_operating_system(inputs.timer, sender)?;
    let (sender, observations) = tokio::sync::mpsc::channel(256);
    let control = crate::fabric_consistency::raft::ChannelReplicaPort::new(
        crate::fabric_consistency::raft::ReplicaConfig {
            service_id: group.service_id.clone(),
            service_generation: plan.state.profile.service_generation,
            supervision_ref: plan.state.profile.supervision_ref.clone(),
        },
        sender,
    )?;
    let application = application_port(plan, inputs.handler_ref, inputs.registry)?;
    let ports = crate::fabric_consistency::raft::assemble_scoped_concrete_replica(
        identity,
        crate::fabric_consistency::raft::ReplicaAdapterSet {
            durability,
            transport: inputs.transport,
            time,
            application,
            control,
        },
    )?;
    debug_assert!((1..=256).contains(&queue_depth));
    debug_assert_eq!(plan.state.profile.group_binding_ref, group.binding_ref);
    Ok((ports, (inbox, observations)))
}

/// Plan the start over this host's Raft namespace. An empty namespace is a fresh cohort's first
/// start or a replaced disk: either way the member rebuilds, and votes only once every other voter
/// has reported. A recovered plan is admitted for production again.
// r[impl molten.consensus.disk_loss_rebuild_entry]
fn plan_start(
    durability: &mut crate::fabric_consistency::raft::RedbReplicaPort,
    plan: crate::fabric_consistency::raft::ReplicaStartPlan,
    pinned: Option<&crate::fabric_consistency::raft::source::PinnedProductionAdmission>,
) -> crate::failures::Result<crate::fabric_consistency::raft::ReplicaStartPlan> {
    match durability.plan_start(plan)? {
        crate::fabric_consistency::raft::PlannedStart::Empty(plan) => Ok(*plan),
        crate::fabric_consistency::raft::PlannedStart::Recovered(recovered) => {
            let mut plan = recovered.start_plan;
            admit_production(&mut plan, pinned)?;
            Ok(plan)
        }
    }
}

/// Bind `plan` to the start's pinned production admission, if it has one, and accept only the
/// bound denial or exactly that re-verified receipt. Recovery re-derives the denial, so a
/// recovered plan is bound again.
// r[impl molten.fabric_consistency.production_admission_consumers]
fn admit_production(
    plan: &mut crate::fabric_consistency::raft::ReplicaStartPlan,
    pinned: Option<&crate::fabric_consistency::raft::source::PinnedProductionAdmission>,
) -> crate::failures::Result<()> {
    if let Some(pinned) = pinned {
        pinned.stamp(plan)?;
    }
    if !crate::fabric_consistency::raft::is_plan_production_accepted(plan, pinned)? {
        return Err(crate::failures::Failure::invalid_harness(
            "live registry accepts only the bound denial or its pinned production admission",
        ));
    }
    Ok(())
}

/// Catalog profile, public peer cohort and durable state must match the admitted group before
/// planning.
fn admit_cohort(input: &Startup) -> crate::failures::Result<()> {
    let is_identity_mismatch = input.host.profile.group != input.group.group_id
        || input.host.profile.service != input.group.service_id
        || input.host.profile.keys.first().map(String::as_str) != Some(input.registry.object_key());
    let profile_values: std::collections::BTreeSet<_> = input.host.profile.values.iter().copied().collect();
    let registry_values: std::collections::BTreeSet<_> = input.registry.values().into_iter().collect();
    let host_peers: std::collections::BTreeSet<_> = input.host.peers.keys().cloned().collect();
    let voters: std::collections::BTreeSet<_> = input.membership.voters.iter().cloned().collect();
    if is_identity_mismatch || profile_values != registry_values || host_peers != voters {
        return Err(crate::failures::Failure::invalid_harness(
            "registry profile or public peer cohort does not match admitted group",
        ));
    }
    if input.host.peers.get(&input.node_id) != Some(&input.host.endpoint) {
        return Err(crate::failures::Failure::invalid_harness("public endpoint is not the admitted local peer"));
    }
    if !input.is_recovery
        && (!input.durability.adapter().state().durable_log.is_empty()
            || !input.durability.adapter().state().snapshots.is_empty())
    {
        return Err(crate::failures::Failure::invalid_harness(
            "existing registry durable state requires recovery startup",
        ));
    }
    debug_assert_eq!(host_peers, voters);
    debug_assert_eq!(profile_values, registry_values);
    Ok(())
}

fn replica_bindings(bindings: Vec<PortBinding>) -> Vec<crate::fabric_consistency::raft::ReplicaPortBinding> {
    bindings
        .into_iter()
        .map(|binding| crate::fabric_consistency::raft::ReplicaPortBinding {
            port_id: binding.port_id,
            version: binding.version,
            implementation_profile: binding.implementation_profile,
            binding_ref: binding.binding_ref,
        })
        .collect()
}

fn application_port(
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
    handler_ref: String,
    registry: super::super::setup::registry::Catalog,
) -> crate::failures::Result<crate::fabric_consistency::raft::AdmittedReplicaPort<super::super::setup::registry::Catalog>>
{
    crate::fabric_consistency::raft::AdmittedReplicaPort::new(
        crate::fabric_consistency::raft::ServiceReplicaConfig {
            group_binding_ref: plan.state.profile.group_binding_ref.clone(),
            application_manifest_ref: plan.application_manifest_ref.clone(),
            handler_ref,
            command_schema_refs: [registry.schema_ref().to_string()].into(),
            initial_applied_index: 0,
        },
        registry,
    )
}

fn identity(
    group: &crate::fabric_consistency::Group,
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
) -> crate::fabric_consistency::raft::ReplicaRuntimePortIdentity {
    crate::fabric_consistency::raft::ReplicaRuntimePortIdentity {
        service_id: group.service_id.clone(),
        service_generation: plan.state.profile.service_generation,
        group_binding_ref: plan.state.profile.group_binding_ref.clone(),
        application_manifest_ref: group.application_manifest_ref.clone(),
        protocol_ref: plan.state.profile.protocol_ref.clone(),
        durable_log_ref: plan.state.profile.durable_log_ref.clone(),
        snapshot_store_ref: plan.state.profile.snapshot_store_ref.clone(),
        timer_profile_ref: plan.state.profile.timer_profile_ref.clone(),
        entropy_profile_ref: plan.state.profile.entropy_profile_ref.clone(),
        membership_ref: plan.state.membership.membership_ref.clone(),
        placement_ref: plan.state.profile.placement_ref.clone(),
        fencing_ref: plan.state.profile.fencing_ref.clone(),
        supervision_ref: plan.state.profile.supervision_ref.clone(),
        resource_profile_ref: plan.state.profile.resource_profile_ref.clone(),
        fabric_binding_refs: plan.port_binding_refs.clone(),
    }
}
