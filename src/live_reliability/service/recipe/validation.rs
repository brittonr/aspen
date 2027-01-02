pub(super) fn input(input: &super::Input) -> crate::failures::Result<()> {
    let is_run_or_timing_bad = input.run_id.is_empty()
        || input.run_id.len() > 256
        || input.group.service_generation != 1
        || !(1..=30000).contains(&input.tick_ms);
    let is_policy_window_bad = input.operator.policy_generation == 0
        || input.operator.not_before_ms >= input.operator.expires_at_ms
        || input.operator.expires_at_ms.saturating_sub(input.operator.not_before_ms)
            > input.operator.max_grant_lifetime_ms;
    let is_ops_bad = input.operator.allowed_operations.is_empty() || input.operator.allowed_operations.len() > 32;
    if is_run_or_timing_bad || is_policy_window_bad || is_ops_bad {
        return Err(super::invalid("invalid bounded experimental policy, generation, or timing"));
    }
    super::super::super::profile::admit(&input.workload)
        .map_err(|issue| super::invalid(format!("workload admission: {issue:?}")))?;
    super::super::setup::registry::Catalog::new(input.registry.clone())?;
    let is_group_mismatch =
        input.workload.group != input.group.group_id || input.workload.service != input.group.service_id;
    let workload_values: std::collections::BTreeSet<_> = input.workload.values.iter().copied().collect();
    let registry_values: std::collections::BTreeSet<_> = input.registry.endpoints.keys().copied().collect();
    let is_corpus_mismatch =
        input.workload.keys != [input.registry.object_key.clone()] || workload_values != registry_values;
    if is_group_mismatch || is_corpus_mismatch {
        return Err(super::invalid("recipe workload and registry corpus differ"));
    }
    let voters =
        crate::fabric_consistency::raft::implementation_voter_count(&input.group.engine_implementation_profile);
    if voters.is_none() || voters != crate::fabric_consistency::raft::admitted_voter_count(input.nodes.len()) {
        return Err(super::invalid("recipe node count differs from the engine profile's static voter count"));
    }
    let unique = |values: Vec<String>| values.iter().collect::<std::collections::BTreeSet<_>>().len() == values.len();
    let is_ids_or_endpoints_dup = !unique(input.nodes.iter().map(|node| node.node_id.clone()).collect())
        || !unique(input.nodes.iter().map(|node| node.endpoint.to_string()).collect());
    let is_binds_or_grants_dup = !unique(input.nodes.iter().map(|node| node.bind_addr.to_string()).collect())
        || !unique(input.nodes.iter().map(|node| node.grant_id.clone()).collect());
    if is_ids_or_endpoints_dup || is_binds_or_grants_dup {
        return Err(super::invalid("recipe node IDs, endpoints, bindings, and grant IDs must be unique"));
    }
    crate::codec::validate_content_ref(&input.handler_ref)?;
    keys(input)?;
    for node in &input.nodes {
        node_input(node)?;
    }
    debug_assert!(!input.nodes.is_empty());
    debug_assert_eq!(input.workload.group, input.group.group_id);
    Ok(())
}

fn keys(input: &super::Input) -> crate::failures::Result<()> {
    let operator = key(&input.operator.public_key)?;
    let mut transport_keys = std::collections::BTreeSet::new();
    let mut probe_keys = std::collections::BTreeSet::new();
    let mut client_keys = std::collections::BTreeSet::new();
    for node in &input.nodes {
        if !transport_keys.insert(key(&node.transport_public_key)?) || !probe_keys.insert(key(&node.probe_public_key)?)
        {
            return Err(super::invalid("transport and probe keys must each be unique across nodes"));
        }
        client_keys.insert(key(&node.client_public_key)?);
    }
    let is_reuses_operator =
        transport_keys.contains(&operator) || probe_keys.contains(&operator) || client_keys.contains(&operator);
    let is_roles_overlap = !transport_keys.is_disjoint(&probe_keys)
        || !transport_keys.is_disjoint(&client_keys)
        || !probe_keys.is_disjoint(&client_keys);
    if is_reuses_operator || is_roles_overlap {
        return Err(super::invalid("operator, transport, probe and client signing purposes must be separated"));
    }
    debug_assert_eq!(transport_keys.len(), input.nodes.len());
    debug_assert_eq!(probe_keys.len(), input.nodes.len());
    Ok(())
}

fn key(value: &str) -> crate::failures::Result<String> {
    let key: iroh::PublicKey = value.parse().map_err(|_| super::invalid("invalid recipe public key"))?;
    if key.to_string() != value {
        return Err(super::invalid("public key must use its canonical spelling"));
    }
    Ok(key.to_string())
}

fn node_input(node: &super::NodeInput) -> crate::failures::Result<()> {
    let is_bad_ids =
        node.node_id.is_empty() || node.node_id.len() > 256 || node.grant_id.is_empty() || node.grant_id.len() > 256;
    let sockets = [node.endpoint, node.bind_addr, node.client_bind_addr];
    let is_bad_sockets = sockets.iter().any(|sock| sock.port() == 0 || sock.ip().is_unspecified());
    let is_duplicate_sockets = node.bind_addr == node.client_bind_addr
        || node.endpoint == node.bind_addr
        || node.endpoint == node.client_bind_addr;
    if is_bad_ids || is_bad_sockets {
        return Err(super::invalid("recipe requires explicit nonzero distinct sockets and bounded node identities"));
    }
    if is_duplicate_sockets || node.bindings.len() != 7 {
        return Err(super::invalid("recipe requires explicit nonzero distinct sockets and bounded node identities"));
    }
    for reference in [
        &node.source_binding_ref,
        &node.client_scope_ref,
        &node.transport_capability_ref,
        &node.time_capability_ref,
        &node.listener_identity_ref,
        &node.peer_context_ref,
        &node.locator_cohort_ref,
        &node.transport_session_ref,
        &node.supervision_ref,
    ] {
        crate::codec::validate_content_ref(reference)?;
    }
    crate::node_state::RelativePath::parse(&node.transport_key_file)?;
    crate::node_state::RelativePath::parse(&node.health_path)?;
    crate::local_store::Locator::parse(&node.storage_namespace)?;
    node.validity.clone().into_cohort()?;
    unicast_admission(node)?;
    debug_assert_eq!(node.bindings.len(), 7);
    debug_assert_ne!(node.endpoint, node.bind_addr);
    Ok(())
}

/// A unicast bind admission names a content reference, an exportable non-loopback listener socket
/// and a client bind on the same IP, so a bad recipe is denied before any grant is signed.
// r[impl molten.consensus.live_service_unicast_bind]
fn unicast_admission(node: &super::NodeInput) -> crate::failures::Result<()> {
    let Some(reference) = &node.unicast_bind_ref else {
        return Ok(());
    };
    crate::codec::validate_content_ref(reference)?;
    if node.bind_addr.ip().is_loopback()
        || crate::fabric_transport::admit_ip_hint(&node.bind_addr).is_err()
        || node.client_bind_addr.ip() != node.bind_addr.ip()
    {
        return Err(super::invalid("recipe unicast bind admission does not name the node's exportable sockets"));
    }
    Ok(())
}

pub(super) fn configuration(
    config: &super::super::setup::decoder::Configuration,
    group: &crate::fabric_consistency::Group,
) -> crate::failures::Result<()> {
    config.admission.validate()?;
    super::super::setup::decoder::admit_failover(config)?;
    super::super::setup::snapshot::admit_configuration(config)?;
    let bindings = config
        .bindings
        .iter()
        .map(|binding| crate::fabric_consistency::raft::ReplicaPortBinding {
            port_id: binding.port_id.clone(),
            version: binding.version.clone(),
            implementation_profile: binding.implementation_profile.clone(),
            binding_ref: binding.binding_ref.clone(),
        })
        .collect();
    let plan =
        crate::fabric_consistency::raft::plan_live_replica_start(crate::fabric_consistency::raft::ReplicaStartInput {
            group: group.clone(),
            node_id: config.node_id.clone(),
            membership: config.membership.decode(),
            profile: config.replica.decode(),
            port_bindings: bindings,
        })?;
    // Recipe authoring holds no pinned decision: production admission binds only when a serving
    // node pins its declared environment's decision, so a recipe plan must be the bound denial.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    if !crate::fabric_consistency::raft::is_plan_production_accepted(&plan, None)? {
        return Err(super::invalid("experimental recipe cannot admit production"));
    }
    debug_assert_eq!(plan.state.node_id, config.node_id);
    debug_assert!(!plan.state.profile.group_binding_ref.is_empty());
    Ok(())
}
