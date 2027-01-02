pub(super) fn build(
    source: &super::Source,
    service: &molten::node_service_host::codec::ExtensionInput,
    cohort: &super::transport::Cohort,
    index: usize,
) -> super::Result<(
    molten::collaboration_scope::native_runtime::Input,
    molten::node_service_host::effects::config::Configuration,
)> {
    let manifest = service.admit_manifest()?;
    let membership_ref = membership(cohort)?;
    let group = group(service, manifest.manifest_ref(), membership_ref.clone());
    let activation = molten::collaboration_scope::native_runtime::Activation {
        request_ref: super::reference("collaboration-native-group-attach-request"),
        authority_refs: vec![service.authority.authority_ref.clone()],
        result_ref: super::reference("collaboration-native-group-attach-result"),
        evidence_refs: vec![source.validation.selected_output_validation_ref.clone()],
    };
    let active = super::activation::activate(&group, &activation)?;
    let mechanisms = &cohort.mechanisms;
    let time = molten::live_reliability::service::Time {
        profile: mechanisms.time.clone(),
        capability_ref: super::reference("collaboration-logical-time-capability"),
        tick_ms: 10,
    };
    let installation_ref = installation(&manifest, service)?;
    let bindings = bindings(&manifest);
    let input = input(source, service, cohort, index, Parts {
        group,
        activation,
        membership_ref,
        active: &active,
        mechanisms,
        time,
        installation_ref,
        bindings,
    })?;
    let authority = molten::codec::record("collaboration-native-authority-v1", vec![molten::codec::string(
        "operator-scope-authority",
    )]);
    let bytes = molten::collaboration_scope::native_runtime::encode(&input, &authority)?;
    let runtime_ref = molten::codec::content_ref_from_bytes(&bytes);
    source.root.write_new(&molten::node_state::RelativePath::parse(super::RUNTIME)?, &bytes)?;
    let effects = effects(service, &manifest, &input, runtime_ref)?;
    debug_assert!(!bytes.is_empty());
    debug_assert!(!effects.bindings.is_empty());
    Ok((input, effects))
}

/// The declared cohort's exact membership identity.
fn membership(cohort: &super::transport::Cohort) -> super::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("collaboration-native-membership-v1", vec![
        molten::codec::sequence(cohort.nodes.iter().map(molten::codec::string).collect()),
    ]))
    .map_err(Into::into)
}

/// The installation identity binds service, manifest, generation, and exact required bindings.
fn installation(
    manifest: &molten::system_extension::AdmittedManifest,
    service: &molten::node_service_host::codec::ExtensionInput,
) -> super::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("collaboration-installation-v1", vec![
        molten::codec::string(super::SERVICE),
        molten::codec::string(manifest.manifest_ref()),
        molten::codec::u64_value(1),
        molten::codec::u64_value(service.manifest.resources.max_inflight_bytes),
        molten::codec::sequence(
            manifest
                .required_port_bindings()
                .iter()
                .map(|binding| molten::codec::string(&binding.binding_ref))
                .collect(),
        ),
    ]))
    .map_err(Into::into)
}

/// The admitted port bindings, bounded by the declared manifest.
fn bindings(
    manifest: &molten::system_extension::AdmittedManifest,
) -> Vec<molten::live_reliability::service::PortBinding> {
    manifest
        .required_port_bindings()
        .iter()
        .filter(|binding| {
            [
                molten::fabric_transport::FABRIC_TRANSPORT_PORT_ID,
                molten::fabric_durability::FABRIC_DURABLE_LOG_PORT_ID,
                molten::fabric_durability::FABRIC_SNAPSHOT_PORT_ID,
                molten::fabric_time::FABRIC_TIMER_PORT_ID,
                molten::fabric_time::FABRIC_ENTROPY_PORT_ID,
                molten::fabric_membership::FABRIC_MEMBERSHIP_PORT_ID,
                molten::fabric_membership::FABRIC_PLACEMENT_PORT_ID,
            ]
            .contains(&binding.binding.key.port_id.as_str())
        })
        .map(|binding| molten::live_reliability::service::PortBinding {
            port_id: binding.binding.key.port_id.clone(),
            version: binding.binding.key.version.clone(),
            implementation_profile: binding.binding.implementation_profile.clone(),
            binding_ref: binding.binding_ref.clone(),
        })
        .collect()
}

/// Everything the runtime input needs besides the node and cohort positions.
struct Parts<'a> {
    group: molten::live_reliability::service::Group,
    activation: molten::collaboration_scope::native_runtime::Activation,
    membership_ref: String,
    active: &'a molten::fabric_consistency::Group,
    mechanisms: &'a molten::live_reliability::service::profiles::Experimental,
    time: molten::live_reliability::service::Time,
    installation_ref: String,
    bindings: Vec<molten::live_reliability::service::PortBinding>,
}

/// The encoded runtime input; it names this node's exact cohort position.
fn input(
    source: &super::Source,
    service: &molten::node_service_host::codec::ExtensionInput,
    cohort: &super::transport::Cohort,
    index: usize,
    parts: Parts<'_>,
) -> super::Result<molten::collaboration_scope::native_runtime::Input> {
    Ok(molten::collaboration_scope::native_runtime::Input {
        replica: replica(parts.active, parts.mechanisms)?,
        group: parts.group,
        activation: parts.activation,
        membership: molten::live_reliability::service::Membership {
            membership_ref: parts.membership_ref,
            config_epoch: 1,
            voters: cohort.nodes.clone(),
        },
        bindings: parts.bindings,
        node_id: cohort.nodes[index].clone(),
        installation_ref: parts.installation_ref,
        policy_ref: service.executable.policy_ref.clone(),
        resource_ref: service.executable.resource_ref.clone(),
        raft_store: store(StoreSpec {
            profile: super::SERVICE,
            storage: "collaboration-raft",
        })?,
        scope_store: store(StoreSpec {
            profile: "collaboration-scope",
            storage: "collaboration-scope",
        })?,
        replay_store: store(StoreSpec {
            profile: "collaboration-replay",
            storage: "collaboration-replay",
        })?,
        callback_namespace: service.cache_namespace.clone(),
        transport: cohort.configuration(source, index)?,
        time: parts.time,
        handler_ref: super::reference("collaboration-native-handler"),
        session_ref: super::reference(&format!("collaboration-native-session:{}", cohort.nodes[index])),
        ingress_slots: 64,
        ingress_delivery_cap: 4096,
        ingress_delivery_window_ms: 1000,
        timeout_ms: 30_000,
        genesis: Some(molten::collaboration_scope::native_runtime::Genesis {
            consistency_epoch: 1,
            revocation_ref: super::reference("collaboration-empty-genesis-revocation"),
            observation_ref: super::reference("collaboration-empty-genesis-observation"),
        }),
    })
}

fn group(
    service: &molten::node_service_host::codec::ExtensionInput,
    manifest_ref: &str,
    membership_ref: String,
) -> molten::live_reliability::service::Group {
    molten::live_reliability::service::Group {
        group_id: super::GROUP_ID.into(),
        extension_id: molten::collaboration_scope::EXTENSION_ID.into(),
        service_id: super::SERVICE.into(),
        service_generation: 1,
        application_manifest_ref: manifest_ref.into(),
        engine_algorithm_profile: molten::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE.into(),
        engine_implementation_profile: molten::fabric_consistency::raft::LIVE_RAFT_IMPLEMENTATION_PROFILE.into(),
        membership_ref,
        config_epoch: 1,
        placement_ref: super::reference("collaboration-static-loopback-placement"),
        fencing_ref: super::reference("collaboration-native-fencing"),
        fencing_epoch: 1,
        resource_profile_ref: service.executable.resource_ref.clone(),
        policy_refs: service.manifest.policy_refs.clone(),
        non_claims: vec![
            "consistency-does-not-prove-extension-semantics".to_string(),
            "local-status-is-not-quorum-currentness".to_string(),
        ],
        max_command_bytes: 65536,
        max_in_flight_operations: 64,
    }
}

struct StoreSpec<'a> {
    profile: &'a str,
    storage: &'a str,
}

fn store(spec: StoreSpec<'_>) -> super::Result<molten::live_reliability::service::Durability> {
    let mechanisms = super::mechanisms::experimental(spec.profile)?;
    Ok(molten::live_reliability::service::Durability {
        profile: mechanisms.durable,
        namespace: mechanisms.namespace,
        storage_namespace: spec.storage.into(),
    })
}

fn replica(
    group: &molten::fabric_consistency::Group,
    mechanisms: &molten::live_reliability::service::profiles::Experimental,
) -> super::Result<molten::live_reliability::service::Replica> {
    let transport = mechanisms.transport.clone().into_profile()?;
    let protocol = mechanisms.protocol.clone().into_descriptor(&transport)?;
    let protocol_ref =
        molten::codec::canonical_hash(&molten::codec::record("collaboration-native-protocol-v1", vec![
            molten::codec::string(&protocol.protocol_id),
            molten::codec::string(&protocol.version),
            molten::codec::string(&protocol.alpn),
            molten::codec::u64_value(protocol.generation),
        ]))?;
    let time = mechanisms.time.clone().into_descriptor()?;
    let durability = mechanisms.durable.clone().into_profile()?;
    let mut profile = molten::live_reliability::service::Replica {
        profile_ref: String::new(),
        group_binding_ref: group.binding_ref.clone(),
        service_generation: 1,
        protocol_ref,
        durable_log_ref: durability.profile.profile_ref.clone(),
        snapshot_store_ref: durability.profile.profile_ref,
        timer_profile_ref: time.profile.profile_ref.clone(),
        entropy_profile_ref: time.profile.profile_ref,
        placement_ref: group.placement_ref.clone(),
        fencing_ref: group.fencing_ref.clone(),
        fencing_epoch: 1,
        supervision_ref: super::reference("collaboration-native-supervision"),
        resource_profile_ref: group.resource_profile_ref.clone(),
        // This signed-source rail performs slow independent source checks between operations.
        heartbeat_ticks: 200,
        election_min_ticks: 600,
        election_max_ticks: 1200,
        max_log_entries: 4096,
        snapshot_threshold_entries: 2048,
        request_retention_entries: 256,
        max_message_entries: 64,
        max_effects_per_step: 128,
    };
    let mut definition = serde_json::to_value(&profile)?;
    definition.as_object_mut().ok_or("replica definition object")?.remove("profile_ref");
    profile.profile_ref = molten::live_reliability::checker::canonical_ref(&serde_json::json!({
        "schema": "molten.experimental-replica-definition.v1", "profile": definition
    }))?;
    debug_assert!(!profile.profile_ref.is_empty());
    debug_assert!(profile.election_max_ticks > profile.election_min_ticks);
    Ok(profile)
}

fn effects(
    service: &molten::node_service_host::codec::ExtensionInput,
    manifest: &molten::system_extension::AdmittedManifest,
    input: &molten::collaboration_scope::native_runtime::Input,
    runtime_ref: String,
) -> super::Result<molten::node_service_host::effects::config::Configuration> {
    let binding = manifest
        .binding_for(&molten::fabric::FabricPortKey {
            port_id: molten::collaboration_scope::COMMIT_PORT_ID.into(),
            version: molten::collaboration_scope::COMMIT_PORT_VERSION.into(),
        })
        .ok_or("actual admitted native commit binding missing")?;
    debug_assert!(!binding.binding_ref.is_empty());
    debug_assert!(!runtime_ref.is_empty());
    Ok(molten::node_service_host::effects::config::Configuration {
        bindings: vec![molten::node_service_host::effects::config::Binding {
            service_id: super::SERVICE.into(),
            manifest_ref: manifest.manifest_ref().into(),
            port_binding_ref: binding.binding_ref.clone(),
            port_id: molten::collaboration_scope::COMMIT_PORT_ID.into(),
            port_version: molten::collaboration_scope::COMMIT_PORT_VERSION.into(),
            operation: molten::collaboration_scope::COMMIT_OPERATION.into(),
            group_ref: input.replica.group_binding_ref.clone(),
            generation: 1,
            policy_ref: service.executable.policy_ref.clone(),
            resource_ref: service.executable.resource_ref.clone(),
            installation_ref: input.installation_ref.clone(),
            runtime_artifact: super::RUNTIME.into(),
            runtime_ref,
        }],
    })
}
