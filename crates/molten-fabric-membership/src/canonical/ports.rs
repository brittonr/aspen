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
        debug_assert!(!bound_ports.is_empty());
        debug_assert!(bound_ports.len() <= MEMBERSHIP_PORT_COUNT);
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
        self.admit_scope(profile, ScopeCheck {
            port_id: FABRIC_PLACEMENT_PORT_ID,
            service_id,
            generation,
        })?;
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
        self.admit_scope(profile, ScopeCheck {
            port_id: FABRIC_ASSIGNMENT_PORT_ID,
            service_id: &assignment.service_id,
            generation: assignment.service_generation,
        })?;
        let issues = validate_assignment(assignment);
        if !issues.is_empty() {
            return Err(validation_error("extension assignment", &issues));
        }
        Ok(())
    }

    fn admit_scope(&self, profile: &Profile, check: ScopeCheck<'_>) -> molten_node_host::error::Result<()> {
        if self.profile_id != profile.profile.profile_id {
            return Err(molten_node_host::error::Failure::invalid_harness("membership profile substitution denied"));
        }
        if !self.bound_ports.iter().any(|bound| bound == check.port_id) {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "membership or placement port {} is not bound to the system extension",
                check.port_id
            )));
        }
        if self.service_id != check.service_id {
            return Err(molten_node_host::error::Failure::invalid_harness("membership service identity mismatch"));
        }
        if self.generation != check.generation {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "membership or placement operation uses a stale service generation",
            ));
        }
        debug_assert_eq!(self.profile_id, profile.profile.profile_id);
        debug_assert_eq!(self.generation, check.generation);
        Ok(())
    }
}

struct ScopeCheck<'a> {
    port_id: &'a str,
    service_id: &'a str,
    generation: u64,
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
    let descriptors: Vec<_> = roster_port_definitions(provider_determinism, provider_replay)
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
        .collect();
    debug_assert_eq!(descriptors.len(), MEMBERSHIP_PORT_COUNT);
    debug_assert!(descriptors.iter().all(|descriptor| descriptor.enabled));
    descriptors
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

fn roster_port_definitions(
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
