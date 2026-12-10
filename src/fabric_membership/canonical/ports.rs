use super::*;

impl ExtensionPlacementContext {
    pub fn from_host<E: SystemExtensionExecutor>(
        host: &crate::system_extension::Dispatcher<E>,
        profile: &Profile,
    ) -> crate::failures::Result<Self> {
        let mut bound_ports = Vec::with_capacity(MEMBERSHIP_PORT_COUNT);
        for port_id in port_ids() {
            let key = crate::fabric::FabricPortKey {
                port_id: port_id.to_string(),
                version: FABRIC_MEMBERSHIP_PORT_VERSION.to_string(),
            };
            if let Some(binding) = host.manifest().binding_for(&key) {
                if binding.binding.implementation_profile != profile.profile.profile_id {
                    return Err(crate::failures::Failure::invalid_harness(format!(
                        "system-extension membership profile {} does not match {}",
                        binding.binding.implementation_profile, profile.profile.profile_id
                    )));
                }
                bound_ports.push(port_id.to_string());
            }
        }
        if bound_ports.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(
                "system extension has no admitted membership or placement fabric port binding",
            ));
        }
        Ok(Self {
            service_id: host.manifest().manifest().service_id.clone(),
            generation: host.state().generation.get(),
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
    ) -> crate::failures::Result<()> {
        self.admit_scope(profile, FABRIC_PLACEMENT_PORT_ID, service_id, generation)?;
        if view.admitted.profile.profile_ref != self.source_profile_ref {
            return Err(crate::failures::Failure::invalid_harness(
                "placement view uses a substituted membership source profile",
            ));
        }
        Ok(())
    }

    pub fn admit_assignment(&self, profile: &Profile, assignment: &RoleAssignment) -> crate::failures::Result<()> {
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
    ) -> crate::failures::Result<()> {
        if self.profile_id != profile.profile.profile_id {
            return Err(crate::failures::Failure::invalid_harness("membership profile substitution denied"));
        }
        if !self.bound_ports.iter().any(|bound| bound == port_id) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "membership or placement port {port_id} is not bound to the system extension"
            )));
        }
        if self.service_id != service_id {
            return Err(crate::failures::Failure::invalid_harness("membership service identity mismatch"));
        }
        if self.generation != generation {
            return Err(crate::failures::Failure::invalid_harness(
                "membership or placement operation uses a stale service generation",
            ));
        }
        Ok(())
    }
}

// r[impl molten.fabric_membership.live_sim_parity]
pub fn port_descriptors(profile: &Profile) -> Vec<crate::fabric::FabricPortDescriptor> {
    let (provider_determinism, provider_replay) = provider_replay_classes(profile.profile.provider_kind);
    let definitions = membership_port_definitions(provider_determinism, provider_replay);
    let mut descriptors = Vec::with_capacity(MEMBERSHIP_PORT_COUNT);
    for (port_id, class, operations, output_schema, determinism, replay, authorities) in definitions {
        descriptors.push(crate::fabric::FabricPortDescriptor {
            schema: crate::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
            port_id: port_id.to_string(),
            version: FABRIC_MEMBERSHIP_PORT_VERSION.to_string(),
            class,
            operation_classes: operations.into_iter().map(str::to_string).collect(),
            input_schema_refs: vec![MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_string()],
            output_schema_refs: vec![output_schema.to_string()],
            authority_requirements: authorities,
            resource_requirements: vec![
                crate::fabric::FabricResource::Memory,
                crate::fabric::FabricResource::LogicalTime,
            ],
            determinism,
            replay,
            implementation_profile: profile.profile.profile_id.clone(),
            conformance_refs: vec![profile.admission_ref.clone(), profile.profile.profile_ref.clone()],
            non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
            enabled: true,
        });
    }
    descriptors
}

/// A membership port's id, class, operations, output schema, determinism, replay, and authorities.
type PortDefinition = (
    &'static str,
    crate::fabric::FabricPortClass,
    Vec<&'static str>,
    &'static str,
    crate::fabric::DeterminismClass,
    crate::fabric::ReplayClass,
    Vec<crate::fabric::FabricAuthority>,
);

fn provider_replay_classes(
    provider_kind: MembershipProviderKind,
) -> (crate::fabric::DeterminismClass, crate::fabric::ReplayClass) {
    match provider_kind {
        MembershipProviderKind::DeterministicSimulation => (
            crate::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            crate::fabric::ReplayClass::Recompute,
        ),
        MembershipProviderKind::Static => (
            crate::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            crate::fabric::ReplayClass::Recompute,
        ),
        MembershipProviderKind::PolicyManaged | MembershipProviderKind::ConsistencyBacked => {
            (crate::fabric::DeterminismClass::ExternalEffect, crate::fabric::ReplayClass::RecordedEffectRequired)
        }
    }
}

fn membership_port_definitions(
    provider_determinism: crate::fabric::DeterminismClass,
    provider_replay: crate::fabric::ReplayClass,
) -> [PortDefinition; 4] {
    [
        (
            FABRIC_MEMBERSHIP_PORT_ID,
            crate::fabric::FabricPortClass::Membership,
            vec!["snapshot", "eligible-members", "readback"],
            MEMBERSHIP_VIEW_SCHEMA,
            provider_determinism,
            provider_replay,
            vec![
                crate::fabric::FabricAuthority::Membership,
                crate::fabric::FabricAuthority::Policy,
            ],
        ),
        (
            FABRIC_FAILURE_OBSERVATION_PORT_ID,
            crate::fabric::FabricPortClass::Membership,
            vec!["observe", "reduce", "readback"],
            FAILURE_OBSERVATION_SCHEMA,
            provider_determinism,
            provider_replay,
            vec![
                crate::fabric::FabricAuthority::Membership,
                crate::fabric::FabricAuthority::Time,
            ],
        ),
        (
            FABRIC_PLACEMENT_PORT_ID,
            crate::fabric::FabricPortClass::Placement,
            vec!["plan", "explain", "compare"],
            PLACEMENT_PLAN_SCHEMA,
            crate::fabric::DeterminismClass::Pure,
            crate::fabric::ReplayClass::Recompute,
            vec![
                crate::fabric::FabricAuthority::Placement,
                crate::fabric::FabricAuthority::Policy,
                crate::fabric::FabricAuthority::Resources,
            ],
        ),
        (
            FABRIC_ASSIGNMENT_PORT_ID,
            crate::fabric::FabricPortClass::Placement,
            vec![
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
            crate::fabric::DeterminismClass::ExternalEffect,
            crate::fabric::ReplayClass::RecordedEffectRequired,
            vec![
                crate::fabric::FabricAuthority::Placement,
                crate::fabric::FabricAuthority::Supervision,
                crate::fabric::FabricAuthority::DurableState,
            ],
        ),
    ]
}

fn port_ids() -> [&'static str; MEMBERSHIP_PORT_COUNT] {
    [
        FABRIC_MEMBERSHIP_PORT_ID,
        FABRIC_FAILURE_OBSERVATION_PORT_ID,
        FABRIC_PLACEMENT_PORT_ID,
        FABRIC_ASSIGNMENT_PORT_ID,
    ]
}

pub(super) fn role_requirements_value(requirements: &RoleRequirements) -> preserves::IOValue {
    let required_labels = requirements
        .required_labels
        .iter()
        .map(|constraint| {
            crate::codec::record("fabric-required-label-v1", vec![
                crate::codec::string(&constraint.key),
                optional_string(constraint.value.as_deref()),
                crate::codec::string(constraint.minimum_authority.as_str()),
            ])
        })
        .collect();
    let preferred_labels = requirements
        .preferred_labels
        .iter()
        .map(|preference| {
            crate::codec::record("fabric-preferred-label-v1", vec![
                crate::codec::string(&preference.key),
                crate::codec::string(&preference.value),
                crate::codec::string(preference.minimum_authority.as_str()),
                crate::codec::u64_value(u64::from(preference.weight)),
            ])
        })
        .collect();
    crate::codec::record("fabric-role-requirements-v1", vec![
        field("extension-id", crate::codec::string(&requirements.extension_id)),
        field("service-id", crate::codec::string(&requirements.service_id)),
        field("role-kind", crate::codec::string(&requirements.role_kind)),
        field("replica-count", crate::codec::u64_value(u64::from(requirements.replica_count))),
        field("per-replica", resource_value(requirements.per_replica)),
        field("required-features", strings_value(requirements.required_features.iter().map(String::as_str))),
        field("required-labels", crate::codec::sequence(required_labels)),
        field("preferred-labels", crate::codec::sequence(preferred_labels)),
        field(
            "anti-affinity-label-keys",
            strings_value(requirements.anti_affinity_label_keys.iter().map(String::as_str)),
        ),
        field("distinct-nodes", crate::codec::bool_value(requirements.distinct_nodes)),
        field("avoid-suspected", crate::codec::bool_value(requirements.avoid_suspected)),
        field("allow-degraded", crate::codec::bool_value(requirements.allow_degraded)),
    ])
}
