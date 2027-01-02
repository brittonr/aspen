use super::*;

pub(super) const REFERENCE_MAX_CONCURRENT_CALLBACKS: u64 = 1;
const REFERENCE_MAX_QUEUED_EVENTS: u64 = 64;
const REFERENCE_MAX_INFLIGHT_BYTES: u64 = 65_536;
const REFERENCE_MAX_OPEN_STREAMS: u64 = 16;
const REFERENCE_MAX_TIMERS: u64 = 64;
const REFERENCE_MAX_EFFECT_REQUESTS: u64 = 16;
const REFERENCE_CALLBACK_DEADLINE_TICKS: u64 = 1_024;
const REFERENCE_SHUTDOWN_GRACE_TICKS: u64 = 1_024;
const REFERENCE_MAX_RESTART_ATTEMPTS: u64 = 4;
const REFERENCE_EFFECT_BYTES: u64 = 1;
const REFERENCE_INITIAL_GENERATION: u64 = 1;
const REFERENCE_PORT_OPERATION: &str = "apply";

#[derive(Debug, Clone)]
pub struct ServiceExecutor {
    state: ReferenceServiceState,
    operations: std::collections::BTreeMap<String, ReferenceServiceOperation>,
    port_profiles: std::collections::BTreeMap<crate::fabric::FabricPortClass, SimulatedPortProfile>,
    last_transition: Option<ReferenceServiceTransition>,
}

impl ServiceExecutor {
    pub fn new(
        kind: crate::fabric::ReferenceSystemKind,
        operations: std::collections::BTreeMap<String, ReferenceServiceOperation>,
        port_profiles: &[SimulatedPortProfile],
    ) -> crate::failures::Result<Self> {
        Self::recovered(kind, operations, port_profiles, initial_reference_state(kind))
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub fn recovered(
        kind: crate::fabric::ReferenceSystemKind,
        operations: std::collections::BTreeMap<String, ReferenceServiceOperation>,
        port_profiles: &[SimulatedPortProfile],
        state: ReferenceServiceState,
    ) -> crate::failures::Result<Self> {
        if state.kind() != kind {
            return Err(crate::failures::Failure::invalid_harness(
                "recovered reference executor state kind does not match its extension service",
            ));
        }
        if operations.values().any(|operation| operation.kind() != kind) {
            return Err(crate::failures::Failure::invalid_harness(
                "recovered reference executor operation kind does not match its extension service",
            ));
        }
        let port_profiles = port_profiles.iter().cloned().map(|profile| (profile.class, profile)).collect();
        Ok(Self {
            state,
            operations,
            port_profiles,
            last_transition: None,
        })
    }
    pub fn state(&self) -> &ReferenceServiceState {
        &self.state
    }

    pub fn last_transition(&self) -> Option<&ReferenceServiceTransition> {
        self.last_transition.as_ref()
    }

    fn current_state_ref(&self) -> String {
        reference_state_ref(&self.state)
    }
}

impl SystemExtensionExecutor for ServiceExecutor {
    fn execution_profile(&self) -> crate::system_extension::ExecutionProfile {
        crate::system_extension::ExecutionProfile::InProcessNative
    }

    fn invoke(
        &mut self,
        invocation: &crate::system_extension::CallbackInvocation,
    ) -> std::result::Result<crate::system_extension::CallbackOutcome, String> {
        if invocation.callback != crate::system_extension::CallbackKind::Request {
            let state_ref = self.current_state_ref();
            let checkpoint_ref = if invocation.callback == crate::system_extension::CallbackKind::Checkpoint {
                Some(state_ref.clone())
            } else {
                None
            };
            return Ok(crate::system_extension::CallbackOutcome {
                output_refs: vec![state_ref.clone()],
                effects: Vec::new(),
                state_ref: Some(state_ref),
                checkpoint_ref,
                health: crate::system_extension::HealthState::Healthy,
            });
        }
        let payload_ref = invocation
            .payload_ref
            .as_deref()
            .ok_or_else(|| "reference request callback requires a payload ref".to_string())?;
        let operation = self
            .operations
            .get(payload_ref)
            .ok_or_else(|| "reference request payload is not registered".to_string())?;
        let transition = apply_reference_operation(&self.state, operation)
            .map_err(|error| format!("reference service transition denied: {error:?}"))?;
        // The shared local guard runs on every step; a violation is a protocol
        // invariant result under a fail-stop policy, never an admission error.
        guard_reference_transition(&self.state, operation, &transition).map_err(|violation| {
            format!(
                "reference protocol invariant violated: service={} rule={}",
                violation.service.as_str(),
                violation.rule
            )
        })?;
        let effects = transition
            .required_ports
            .iter()
            .map(|class| self.effect_for(*class, payload_ref, invocation.generation, invocation.incarnation))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        self.state = transition.next.clone();
        let state_ref = reference_state_ref(&transition.next);
        let decision_ref = blake3_ref(transition.decision.as_str().as_bytes());
        self.last_transition = Some(transition);
        debug_assert!(!state_ref.is_empty());
        debug_assert!(!decision_ref.is_empty());
        Ok(crate::system_extension::CallbackOutcome {
            output_refs: vec![decision_ref],
            effects,
            state_ref: Some(state_ref),
            checkpoint_ref: None,
            health: crate::system_extension::HealthState::Healthy,
        })
    }
    fn failure_class(&self) -> crate::system_extension::FailureClass {
        crate::system_extension::FailureClass::Retryable
    }
    fn commit_admitted_outcome(
        &mut self,
        _invocation: &crate::system_extension::CallbackInvocation,
        outcome: &crate::system_extension::CallbackOutcome,
    ) -> std::result::Result<(), String> {
        if let Some(state_ref) = &outcome.state_ref
            && *state_ref != self.current_state_ref()
        {
            return Err("admitted outcome state_ref drifted from reference executor state".to_string());
        }
        Ok(())
    }
}

impl ServiceExecutor {
    fn effect_for(
        &self,
        class: crate::fabric::FabricPortClass,
        payload_ref: &str,
        generation: molten_core::system_extension::Generation,
        incarnation: molten_core::system_extension::Incarnation,
    ) -> std::result::Result<crate::system_extension::TypedEffectRequest, String> {
        let profile = self
            .port_profiles
            .get(&class)
            .ok_or_else(|| format!("reference service has no deterministic {} port profile", class.as_str()))?;
        let request_material = format!("{payload_ref}:{}:{}", class.as_str(), generation.get());
        debug_assert!(!profile.port_id.is_empty());
        debug_assert!(!request_material.is_empty());
        Ok(crate::system_extension::TypedEffectRequest {
            incarnation,
            target: crate::system_extension::EffectTarget::FabricPort(crate::fabric::FabricPortKey {
                port_id: profile.port_id.clone(),
                version: profile.version.clone(),
            }),
            operation: REFERENCE_PORT_OPERATION.to_string(),
            input_schema_ref: profile.command_schema_ref.clone(),
            output_schema_ref: profile.event_schema_ref.clone(),
            request_ref: blake3_ref(request_material.as_bytes()),
            generation,
            accounted_bytes: REFERENCE_EFFECT_BYTES,
        })
    }
}

pub fn port_profiles() -> Vec<SimulatedPortProfile> {
    REQUIRED_SIMULATION_PORT_CLASSES
        .into_iter()
        .map(|class| {
            let port_id = port_id(class);
            let descriptor_ref = blake3_ref(format!("descriptor:{port_id}").as_bytes());
            SimulatedPortProfile {
                class,
                port_id,
                version: FABRIC_SIMULATION_PORT_VERSION.to_string(),
                implementation_profile: FABRIC_SIMULATION_PROFILE_ID.to_string(),
                descriptor_ref,
                command_schema_ref: command_schema(class),
                event_schema_ref: event_schema(class),
                deterministic: true,
                declared_faults: declared_faults(class),
            }
        })
        .collect()
}

pub fn port_descriptors(profiles: &[SimulatedPortProfile]) -> Vec<crate::fabric::FabricPortDescriptor> {
    profiles
        .iter()
        .map(|profile| crate::fabric::FabricPortDescriptor {
            schema: crate::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
            port_id: profile.port_id.clone(),
            version: profile.version.clone(),
            class: profile.class,
            operation_classes: vec![REFERENCE_PORT_OPERATION.to_string()],
            input_schema_refs: vec![profile.command_schema_ref.clone()],
            output_schema_refs: vec![profile.event_schema_ref.clone()],
            authority_requirements: vec![authority_for_class(profile.class)],
            resource_requirements: vec![resource_for_class(profile.class)],
            determinism: crate::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            replay: crate::fabric::ReplayClass::Recompute,
            implementation_profile: profile.implementation_profile.clone(),
            conformance_refs: vec![profile.descriptor_ref.clone()],
            non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
            enabled: true,
        })
        .collect()
}

pub fn baseline_manifest_input(
    kind: crate::fabric::ReferenceSystemKind,
    implementation_ref: String,
    profiles: &[SimulatedPortProfile],
) -> crate::failures::Result<crate::system_extension::SystemExtensionManifestInput> {
    let required_classes = required_ports(kind);
    let mut required_ports = Vec::with_capacity(required_classes.len());
    let operation_classes = vec![REFERENCE_PORT_OPERATION.to_string()];
    for class in required_classes {
        let profile = profiles.iter().find(|profile| profile.class == class).ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!("missing {} reference port profile", class.as_str()))
        })?;
        required_ports.push(crate::fabric::FabricPortRequirement {
            port_id: profile.port_id.clone(),
            version: profile.version.clone(),
            class,
            operation_classes: operation_classes.clone(),
            input_schema_refs: vec![profile.command_schema_ref.clone()],
            output_schema_refs: vec![profile.event_schema_ref.clone()],
            allowed_authorities: vec![authority_for_class(class)],
            available_resources: vec![resource_for_class(class)],
            expected_determinism: crate::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            expected_replay: crate::fabric::ReplayClass::Recompute,
            expected_profile: profile.implementation_profile.clone(),
        });
    }
    let service = kind.as_str();
    debug_assert_eq!(required_ports.len(), required_ports.capacity());
    debug_assert!(!service.is_empty());
    Ok(crate::system_extension::SystemExtensionManifestInput {
        schema: crate::system_extension::SYSTEM_EXTENSION_MANIFEST_SCHEMA.to_string(),
        extension_id: format!("molten.reference.{service}.extension"),
        service_id: format!("molten.reference.{service}"),
        implementation_ref,
        callback_groups: "initialize,start,request,health,checkpoint,recover,drain,shutdown"
            .split(',')
            .map(str::to_string)
            .collect(),
        required_ports,
        optional_ports: Vec::new(),
        capability_refs: vec![blake3_ref(format!("capability:{service}").as_bytes())],
        policy_refs: vec![blake3_ref(format!("policy:{service}").as_bytes())],
        provenance_refs: vec![blake3_ref(format!("provenance:{service}").as_bytes())],
        resources: crate::system_extension::ResourceEnvelope {
            max_concurrent_callbacks: REFERENCE_MAX_CONCURRENT_CALLBACKS,
            max_queued_events: REFERENCE_MAX_QUEUED_EVENTS,
            max_inflight_bytes: REFERENCE_MAX_INFLIGHT_BYTES,
            max_open_streams: REFERENCE_MAX_OPEN_STREAMS,
            max_timers: REFERENCE_MAX_TIMERS,
            max_effect_requests: REFERENCE_MAX_EFFECT_REQUESTS,
            callback_deadline_ticks: REFERENCE_CALLBACK_DEADLINE_TICKS,
            shutdown_grace_ticks: REFERENCE_SHUTDOWN_GRACE_TICKS,
            max_restart_attempts: REFERENCE_MAX_RESTART_ATTEMPTS,
            overload_policy: crate::system_extension::OverloadPolicy::UpstreamBackpressure,
        },
        recovery_group: None,
        execution_profile: crate::system_extension::ExecutionProfile::InProcessNative,
        state_schema: format!("molten.reference.{service}.state.v1"),
        compatible_state_schemas: vec![format!("molten.reference.{service}.state.v1")],
        evidence_profile_ref: blake3_ref(format!("evidence:{service}").as_bytes()),
        initial_generation: molten_core::system_extension::Generation::new(REFERENCE_INITIAL_GENERATION),
        non_claims: crate::system_extension::REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS.to_vec(),
    })
}

pub fn required_ports(_kind: crate::fabric::ReferenceSystemKind) -> Vec<crate::fabric::FabricPortClass> {
    REQUIRED_SIMULATION_PORT_CLASSES.to_vec()
}

pub fn all_authorities() -> Vec<crate::fabric::FabricAuthority> {
    let mut authorities = REQUIRED_SIMULATION_PORT_CLASSES.into_iter().map(authority_for_class).collect::<Vec<_>>();
    authorities.sort();
    authorities.dedup();
    authorities
}
