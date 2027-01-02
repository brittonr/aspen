pub(super) fn validate(
    input: &super::Input,
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
    installation: &super::super::super::super::Installation,
    time: &crate::fabric_time::AdmittedTimeProfile,
) -> crate::failures::Result<()> {
    identities(input, plan, installation, time)?;
    resources(input)
}

fn identities(
    input: &super::Input,
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
    installation: &super::super::super::super::Installation,
    time: &crate::fabric_time::AdmittedTimeProfile,
) -> crate::failures::Result<()> {
    let err = || super::codec::invalid("runtime identities or bounded resources differ from admitted host");
    let is_refs_mismatch = !crate::fabric_consistency::raft::is_plan_production_denial(plan)?
        || input.installation_ref != crate::codec::canonical_hash(&installation.status_value())?
        || !input.group.policy_refs.contains(&input.policy_ref);
    let is_profile_mismatch =
        input.resource_ref != input.group.resource_profile_ref || input.replica.timer_profile_ref != time.profile_ref;
    if is_refs_mismatch || is_profile_mismatch {
        return Err(err());
    }
    let expected_peers: std::collections::BTreeSet<_> =
        input.membership.voters.iter().filter(|node| **node != input.node_id).cloned().collect();
    let configured_peers: std::collections::BTreeSet<_> = input.transport.peers.keys().cloned().collect();
    let is_topology_mismatch = input.membership.voters.len() != 3
        || time.kind != crate::fabric_time::TimeProfileKind::Live
        || !time.supported_domains.contains(&crate::fabric_time::TimeDomain::Logical);
    if is_topology_mismatch || configured_peers != expected_peers {
        return Err(err());
    }
    debug_assert_eq!(input.membership.voters.len(), 3);
    debug_assert_eq!(configured_peers, expected_peers);
    validate_bounds_and_namespaces(input, time).map_err(|_| err())
}

fn validate_bounds_and_namespaces(
    input: &super::Input,
    time: &crate::fabric_time::AdmittedTimeProfile,
) -> Result<(), ()> {
    let is_ingress_invalid = !(1..=256).contains(&input.ingress_slots)
        || !(1..=65536).contains(&input.ingress_delivery_cap)
        || !(1..=60000).contains(&input.ingress_delivery_window_ms);
    let is_timeout_invalid = crate::fabric_consistency::raft::validate_retention_bounds(&input.replica.decode())
        .is_err()
        || !(1..=30000).contains(&input.timeout_ms)
        || !(1..=30000).contains(&input.transport.timeout_ms);
    let is_timing_invalid =
        !(1..=30000).contains(&input.time.tick_ms) || !(1..=256).contains(&time.max_scheduler_queue_depth);
    let is_namespace_collision = input.raft_store.storage_namespace == input.scope_store.storage_namespace
        || input.callback_namespace == input.raft_store.storage_namespace
        || input.callback_namespace == input.scope_store.storage_namespace;
    if is_ingress_invalid || is_timeout_invalid {
        return Err(());
    }
    if is_timing_invalid || is_namespace_collision {
        return Err(());
    }
    debug_assert!(input.ingress_slots >= 1);
    debug_assert_ne!(input.raft_store.storage_namespace, input.scope_store.storage_namespace);
    Ok(())
}

fn resources(input: &super::Input) -> crate::failures::Result<()> {
    for reference in [&input.handler_ref, &input.session_ref, &input.time.capability_ref] {
        crate::codec::validate_content_ref(reference)?;
    }
    crate::local_store::Locator::parse(&input.raft_store.storage_namespace)?;
    crate::local_store::Locator::parse(&input.scope_store.storage_namespace)?;
    crate::node_state::RelativePath::parse(&input.callback_namespace)?;
    crate::node_state::RelativePath::parse(&input.transport.key_file)?;
    super::stores::validate(input)?;
    super::transport::validate(input)?;
    if let Some(genesis) = &input.genesis {
        if genesis.consistency_epoch == 0 {
            return Err(super::codec::invalid("empty genesis requires explicit admitted currentness"));
        }
        crate::codec::validate_content_ref(&genesis.revocation_ref)?;
        crate::codec::validate_content_ref(&genesis.observation_ref)?;
    }
    Ok(())
}

pub(super) fn host<E: crate::system_extension::SystemExtensionExecutor>(
    input: &super::Input,
    host: &crate::system_extension::Dispatcher<E>,
    time: &crate::fabric_time::AdmittedTimeProfile,
) -> crate::failures::Result<()> {
    let manifest = host.manifest().manifest();
    if input.group.max_command_bytes > manifest.resources.max_inflight_bytes {
        return Err(super::codec::invalid("group command bytes exceed installed resources"));
    }
    let bindings = host.manifest().required_port_bindings();
    let timer = bindings
        .iter()
        .find(|binding| binding.binding.class == crate::fabric::FabricPortClass::Time)
        .ok_or_else(|| super::codec::invalid("host time binding missing"))?;
    if timer.binding.implementation_profile != time.profile_id {
        return Err(super::codec::invalid("decoded time profile differs from installed implementation"));
    }
    measured_bindings(input, host)?;
    adapter_profiles(input, time)
}

fn measured_bindings<E: crate::system_extension::SystemExtensionExecutor>(
    input: &super::Input,
    host: &crate::system_extension::Dispatcher<E>,
) -> crate::failures::Result<()> {
    if input.bindings.len() != crate::fabric_consistency::raft::REQUIRED_REPLICA_PORTS.len() {
        return Err(super::codec::invalid("exactly seven measured fabric bindings required"));
    }
    for (port_id, version) in crate::fabric_consistency::raft::REQUIRED_REPLICA_PORTS {
        let mut matches =
            input.bindings.iter().filter(|binding| binding.port_id == port_id && binding.version == version);
        let measured = matches.next().ok_or_else(|| super::codec::invalid("missing measured fabric binding"))?;
        if matches.next().is_some() {
            return Err(super::codec::invalid("duplicate measured fabric binding"));
        }
        let actual = host
            .manifest()
            .binding_for(&crate::fabric::FabricPortKey {
                port_id: port_id.into(),
                version: version.into(),
            })
            .ok_or_else(|| super::codec::invalid("missing actual host binding"))?;
        if measured.implementation_profile != actual.binding.implementation_profile
            || measured.binding_ref != actual.binding_ref
        {
            return Err(super::codec::invalid("measured binding differs from running host"));
        }
    }
    debug_assert_eq!(input.bindings.len(), crate::fabric_consistency::raft::REQUIRED_REPLICA_PORTS.len());
    debug_assert!(!input.bindings.is_empty());
    Ok(())
}

fn adapter_profiles(
    input: &super::Input,
    time: &crate::fabric_time::AdmittedTimeProfile,
) -> crate::failures::Result<()> {
    for (port_id, profile_id) in [
        (crate::fabric_transport::FABRIC_TRANSPORT_PORT_ID, &input.transport.profile.profile_id),
        (crate::fabric_durability::FABRIC_DURABLE_LOG_PORT_ID, &input.raft_store.profile.profile_id),
        (crate::fabric_durability::FABRIC_SNAPSHOT_PORT_ID, &input.raft_store.profile.profile_id),
        (crate::fabric_time::FABRIC_TIMER_PORT_ID, &time.profile_id),
        (crate::fabric_time::FABRIC_ENTROPY_PORT_ID, &time.profile_id),
    ] {
        if !input
            .bindings
            .iter()
            .any(|binding| binding.port_id == port_id && &binding.implementation_profile == profile_id)
        {
            return Err(super::codec::invalid("actual adapter profile differs from installed fabric binding"));
        }
    }
    Ok(())
}
