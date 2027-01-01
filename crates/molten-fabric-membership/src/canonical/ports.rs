use super::*;

/// Read-only view of a hosting system-extension dispatcher required to construct an
/// [`ExtensionPlacementContext`].
pub trait MembershipHostDescriptor {
    fn service_id(&self) -> &str;
    fn generation(&self) -> u64;
    fn bound_port_profile(&self, key: &molten_transport_fabric::fabric::FabricPortKey) -> Option<String>;
}

impl ExtensionPlacementContext {
    pub fn from_host<H: MembershipHostDescriptor>(
        host: &H,
        profile: &Profile,
    ) -> molten_node_host::error::Result<Self> {
        let mut bound_ports = Vec::with_capacity(MEMBERSHIP_PORT_COUNT);
        for port_id in [
            FABRIC_MEMBERSHIP_PORT_ID,
            FABRIC_FAILURE_OBSERVATION_PORT_ID,
            FABRIC_PLACEMENT_PORT_ID,
            FABRIC_ASSIGNMENT_PORT_ID,
        ] {
            if let Some(bound_port) = check_bound_port(host, profile, port_id)? {
                bound_ports.push(bound_port);
            }
        }
        if bound_ports.is_empty() {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "system extension has no admitted membership or placement fabric port binding",
            ));
        }
        Ok(Self {
            service_id: host.service_id().to_string(),
            generation: host.generation(),
            profile_id: profile.profile.profile_id.clone(),
            source_profile_ref: profile.profile.profile_ref.clone(),
            bound_ports,
        })
    }

    #[cfg(test)]
    pub(crate) fn from_test_snapshot(
        service_id: &str,
        generation: u64,
        profile: &Profile,
        bound_ports: Vec<String>,
    ) -> Self {
        Self {
            service_id: service_id.to_string(),
            generation,
            profile_id: profile.profile.profile_id.clone(),
            source_profile_ref: profile.profile.profile_ref.clone(),
            bound_ports,
        }
    }

    pub fn admit_plan(
        &self,
        profile: &Profile,
        view: &View,
        service_id: &str,
        generation: u64,
    ) -> molten_node_host::error::Result<()> {
        self.admit_scope(profile, FABRIC_PLACEMENT_PORT_ID, service_id, generation)?;
        if view.admitted.profile.profile_ref != self.source_profile_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "placement view uses a substituted membership source profile",
            ));
        }
        Ok(())
    }

    pub fn admit_assignment(
        &self,
        profile: &Profile,
        assignment: &RoleAssignment,
    ) -> molten_node_host::error::Result<()> {
        self.admit_scope(profile, FABRIC_ASSIGNMENT_PORT_ID, &assignment.service_id, assignment.service_generation)?;
        let issues = validate_assignment(assignment);
        if !issues.is_empty() {
            return Err(validation_error("extension assignment", &issues));
        }
        Ok(())
    }

    fn admit_scope(
        &self,
        profile: &Profile,
        port_id: &str,
        service_id: &str,
        generation: u64,
    ) -> molten_node_host::error::Result<()> {
        if self.profile_id != profile.profile.profile_id {
            return Err(molten_node_host::error::Failure::invalid_harness("membership profile substitution denied"));
        }
        if !self.bound_ports.iter().any(|bound| bound == port_id) {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "membership or placement port {port_id} is not bound to the system extension"
            )));
        }
        if self.service_id != service_id {
            return Err(molten_node_host::error::Failure::invalid_harness("membership service identity mismatch"));
        }
        if self.generation != generation {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "membership or placement operation uses a stale service generation",
            ));
        }
        Ok(())
    }
}

fn check_bound_port<H: MembershipHostDescriptor>(
    host: &H,
    profile: &Profile,
    port_id: &str,
) -> molten_node_host::error::Result<Option<String>> {
    let key = molten_transport_fabric::fabric::FabricPortKey {
        port_id: port_id.to_string(),
        version: FABRIC_MEMBERSHIP_PORT_VERSION.to_string(),
    };
    let Some(implementation_profile) = host.bound_port_profile(&key) else {
        return Ok(None);
    };
    if implementation_profile != profile.profile.profile_id {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "system-extension membership profile {} does not match {}",
            implementation_profile, profile.profile.profile_id
        )));
    }
    Ok(Some(port_id.to_string()))
}

// r[impl molten.fabric_membership.live_sim_parity]
pub fn port_descriptors(profile: &Profile) -> Vec<molten_transport_fabric::fabric::FabricPortDescriptor> {
    let (provider_determinism, provider_replay) = provider_replay_classes(profile.profile.provider_kind);
    membership_port_definitions(provider_determinism, provider_replay)
        .into_iter()
        .map(|(port_id, class, operations, output_schema, determinism, replay, authorities)| {
            molten_transport_fabric::fabric::FabricPortDescriptor {
                schema: molten_transport_fabric::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
                port_id: port_id.to_string(),
                version: FABRIC_MEMBERSHIP_PORT_VERSION.to_string(),
                class,
                operation_classes: operations.iter().copied().map(str::to_string).collect(),
                input_schema_refs: vec![MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_string()],
                output_schema_refs: vec![output_schema.to_string()],
                authority_requirements: authorities,
                resource_requirements: vec![
                    molten_transport_fabric::fabric::FabricResource::Memory,
                    molten_transport_fabric::fabric::FabricResource::LogicalTime,
                ],
                determinism,
                replay,
                implementation_profile: profile.profile.profile_id.clone(),
                conformance_refs: vec![profile.admission_ref.clone(), profile.profile.profile_ref.clone()],
                non_claims: molten_transport_fabric::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
                enabled: true,
            }
        })
        .collect()
}

/// A membership port's id, class, operations, output schema, determinism, replay, and authorities.
type PortDefinition = (
    &'static str,
    molten_transport_fabric::fabric::FabricPortClass,
    &'static [&'static str],
    &'static str,
    molten_transport_fabric::fabric::DeterminismClass,
    molten_transport_fabric::fabric::ReplayClass,
    Vec<molten_transport_fabric::fabric::FabricAuthority>,
);

const fn provider_replay_classes(
    provider_kind: MembershipProviderKind,
) -> (molten_transport_fabric::fabric::DeterminismClass, molten_transport_fabric::fabric::ReplayClass) {
    match provider_kind {
        MembershipProviderKind::DeterministicSimulation | MembershipProviderKind::Static => (
            molten_transport_fabric::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            molten_transport_fabric::fabric::ReplayClass::Recompute,
        ),
        MembershipProviderKind::PolicyManaged | MembershipProviderKind::ConsistencyBacked => (
            molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
            molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
        ),
    }
}

fn membership_port_definitions(
    provider_determinism: molten_transport_fabric::fabric::DeterminismClass,
    provider_replay: molten_transport_fabric::fabric::ReplayClass,
) -> [PortDefinition; 4] {
    [
        (
            FABRIC_MEMBERSHIP_PORT_ID,
            molten_transport_fabric::fabric::FabricPortClass::Membership,
            &["snapshot", "eligible-members", "readback"],
            MEMBERSHIP_VIEW_SCHEMA,
            provider_determinism,
            provider_replay,
            vec![
                molten_transport_fabric::fabric::FabricAuthority::Membership,
                molten_transport_fabric::fabric::FabricAuthority::Policy,
            ],
        ),
        (
            FABRIC_FAILURE_OBSERVATION_PORT_ID,
            molten_transport_fabric::fabric::FabricPortClass::Membership,
            &["observe", "reduce", "readback"],
            FAILURE_OBSERVATION_SCHEMA,
            provider_determinism,
            provider_replay,
            vec![
                molten_transport_fabric::fabric::FabricAuthority::Membership,
                molten_transport_fabric::fabric::FabricAuthority::Time,
            ],
        ),
        (
            FABRIC_PLACEMENT_PORT_ID,
            molten_transport_fabric::fabric::FabricPortClass::Placement,
            &["plan", "explain", "compare"],
            PLACEMENT_PLAN_SCHEMA,
            molten_transport_fabric::fabric::DeterminismClass::Pure,
            molten_transport_fabric::fabric::ReplayClass::Recompute,
            vec![
                molten_transport_fabric::fabric::FabricAuthority::Placement,
                molten_transport_fabric::fabric::FabricAuthority::Policy,
                molten_transport_fabric::fabric::FabricAuthority::Resources,
            ],
        ),
        (
            FABRIC_ASSIGNMENT_PORT_ID,
            molten_transport_fabric::fabric::FabricPortClass::Placement,
            &[
                "propose",
                "reserve",
                "assign",
                "acknowledge",
                "activate",
                "drain",
                "replace",
                "release",
            ],
            ROLE_ASSIGNMENT_SCHEMA,
            molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
            molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
            vec![
                molten_transport_fabric::fabric::FabricAuthority::Placement,
                molten_transport_fabric::fabric::FabricAuthority::Supervision,
                molten_transport_fabric::fabric::FabricAuthority::DurableState,
            ],
        ),
    ]
}

pub(super) fn role_requirements_value(requirements: &RoleRequirements) -> preserves::IOValue {
    let required_labels = requirements
        .required_labels
        .iter()
        .map(|constraint| {
            molten_preserves_shell::record("fabric-required-label-v1", vec![
                molten_preserves_shell::string(&constraint.key),
                optional_string(constraint.value.as_deref()),
                molten_preserves_shell::string(constraint.minimum_authority.as_str()),
            ])
        })
        .collect();
    let preferred_labels = requirements
        .preferred_labels
        .iter()
        .map(|preference| {
            molten_preserves_shell::record("fabric-preferred-label-v1", vec![
                molten_preserves_shell::string(&preference.key),
                molten_preserves_shell::string(&preference.value),
                molten_preserves_shell::string(preference.minimum_authority.as_str()),
                molten_preserves_shell::u64_value(u64::from(preference.weight)),
            ])
        })
        .collect();
    molten_preserves_shell::record("fabric-role-requirements-v1", vec![
        field("extension-id", molten_preserves_shell::string(&requirements.extension_id)),
        field("service-id", molten_preserves_shell::string(&requirements.service_id)),
        field("role-kind", molten_preserves_shell::string(&requirements.role_kind)),
        field("replica-count", molten_preserves_shell::u64_value(u64::from(requirements.replica_count))),
        field("per-replica", resource_value(requirements.per_replica)),
        field("required-features", strings_value(requirements.required_features.iter().map(String::as_str))),
        field("required-labels", molten_preserves_shell::sequence(required_labels)),
        field("preferred-labels", molten_preserves_shell::sequence(preferred_labels)),
        field(
            "anti-affinity-label-keys",
            strings_value(requirements.anti_affinity_label_keys.iter().map(String::as_str)),
        ),
        field(
            "distinct-nodes",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(requirements.distinct_nodes)),
        ),
        field(
            "avoid-suspected",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(requirements.avoid_suspected)),
        ),
        field(
            "allow-degraded",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(requirements.allow_degraded)),
        ),
    ])
}
