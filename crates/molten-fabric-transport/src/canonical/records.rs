use super::*;

pub const FABRIC_TRANSPORT_PORT_ID: &str = "molten.fabric.transport.session";
pub const FABRIC_TRANSPORT_PORT_VERSION: &str = "v1";

pub(super) const TRANSPORT_PROFILE_RECORD: &str = "fabric-transport-profile-v1";
pub(super) const TRANSPORT_TRANSITION_RECORD: &str = "fabric-transport-transition-v1";
pub(super) const TRANSPORT_EVENT_RECORD: &str = "fabric-transport-event-v1";
pub(super) const TRANSPORT_STATUS_RECORD: &str = "fabric-transport-status-v1";
pub(super) const TRANSPORT_INPUT_SCHEMA: &str = "molten.fabric.transport.command.v1";
pub(super) const TRANSPORT_OUTPUT_SCHEMA: &str = "molten.fabric.transport.event.v1";
pub(super) const MAX_CANONICAL_TRANSPORT_EVENTS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: TransportProfile,
    pub profile_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub event_ref: String,
    pub event: TransportEvent,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub transition_ref: String,
    pub profile_ref: String,
    pub decision: TransportTransitionDecision,
    pub events: Vec<Event>,
    pub state: TransportState,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReadback {
    pub profile_ref: String,
    pub adapter_kind: TransportAdapterKind,
    pub active_protocols: u64,
    pub draining_protocols: u64,
    pub active_sessions: u64,
    pub active_streams: u64,
    pub inflight_bytes: u64,
    pub failures: u64,
    pub cancellations: u64,
    pub latest_evidence_ref: Option<String>,
    pub non_claims: Vec<TransportNonClaim>,
    pub status_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.modularity.fabric_boundary.compatibility]
// r[impl molten.fabric_transport.port_contract]
// r[impl molten.fabric_transport.live_sim_parity]
// r[impl molten.fabric_transport.failure_semantics]
pub fn profile(profile: &TransportProfile) -> molten_node_host::error::Result<Profile> {
    validate_transport_profile(profile).map_err(|issues| validation_error("transport profile", &issues))?;
    let value = profile_value(profile);
    let profile_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Profile {
        profile: profile.clone(),
        profile_ref,
        value,
    })
}

#[cfg(any(test, feature = "test-fixtures"))]
pub(crate) fn fixture_profile(profile: TransportProfile) -> Profile {
    let value = profile_value(&profile);
    let profile_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| profile.profile_ref.clone());
    Profile {
        profile,
        profile_ref,
        value,
    }
}

// r[impl molten.fabric_transport.port_contract]
pub fn channel_port_descriptor(profile: &Profile) -> molten_transport_fabric::fabric::FabricPortDescriptor {
    let (determinism, replay) = match profile.profile.adapter_kind {
        TransportAdapterKind::IrohLive => (
            molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
            molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
        ),
        TransportAdapterKind::DeterministicSimulation => (
            molten_transport_fabric::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            molten_transport_fabric::fabric::ReplayClass::Recompute,
        ),
    };
    debug_assert!(!profile.profile.profile_id.is_empty());
    debug_assert!(!profile.profile_ref.is_empty());
    molten_transport_fabric::fabric::FabricPortDescriptor {
        schema: molten_transport_fabric::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: FABRIC_TRANSPORT_PORT_ID.to_string(),
        version: FABRIC_TRANSPORT_PORT_VERSION.to_string(),
        class: molten_transport_fabric::fabric::FabricPortClass::Transport,
        operation_classes: vec![
            "register-protocol".to_string(),
            "transfer-protocol".to_string(),
            "dial".to_string(),
            "accept".to_string(),
            "open-stream".to_string(),
            "send-frame".to_string(),
            "receive-frame".to_string(),
            "send-datagram".to_string(),
            "grant-credit".to_string(),
            "cancel".to_string(),
            "close".to_string(),
            "fail".to_string(),
            "drain".to_string(),
            "cleanup".to_string(),
        ],
        input_schema_refs: vec![TRANSPORT_INPUT_SCHEMA.to_string()],
        output_schema_refs: vec![TRANSPORT_OUTPUT_SCHEMA.to_string()],
        authority_requirements: vec![
            molten_transport_fabric::fabric::FabricAuthority::Transport,
            molten_transport_fabric::fabric::FabricAuthority::ProtocolOwnership,
        ],
        resource_requirements: vec![
            molten_transport_fabric::fabric::FabricResource::NetworkBytes,
            molten_transport_fabric::fabric::FabricResource::Concurrency,
            molten_transport_fabric::fabric::FabricResource::QueueDepth,
            molten_transport_fabric::fabric::FabricResource::LogicalTime,
        ],
        determinism,
        replay,
        implementation_profile: profile.profile.profile_id.clone(),
        conformance_refs: vec![profile.profile_ref.clone()],
        non_claims: molten_transport_fabric::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

// r[impl molten.modularity.fabric_boundary.compatibility]
// r[impl molten.fabric_transport.evidence]
// r[impl molten.fabric_transport.failure_semantics]
pub fn transition(profile: &Profile, transition: TransportTransition) -> molten_node_host::error::Result<Transition> {
    validate_transport_profile(&profile.profile).map_err(|issues| validation_error("transport profile", &issues))?;
    if transition.events.is_empty() || transition.events.len() > MAX_CANONICAL_TRANSPORT_EVENTS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "transport transition event count {} outside canonical bound",
            transition.events.len()
        )));
    }
    for registered in transition.next.protocols.values() {
        validate_protocol_descriptor(&profile.profile, &registered.descriptor)
            .map_err(|issues| validation_error("registered transport protocol", &issues))?;
    }
    let mut events = Vec::with_capacity(transition.events.len());
    for event in transition.events {
        events.push(self::event(event)?);
    }
    let event_refs = events.iter().map(|event| event.event_ref.as_str());
    let value = molten_preserves_shell::record(TRANSPORT_TRANSITION_RECORD, vec![
        molten_preserves_shell::string(TRANSPORT_EVENT_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("decision", molten_preserves_shell::string(transition.decision.as_str())),
        field("event-refs", strings_value(event_refs)),
        field("automatic-retry-count", molten_preserves_shell::u64_value(transition.automatic_retry_count)),
        field("active-protocols", count_value(transition.next.protocols.len())?),
        field("known-sessions", count_value(transition.next.sessions.len())?),
        field("non-claims", strings_value(profile.profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "pure-transition-admitted",
            "adapter-handles-excluded",
            "generation-correlated",
            "bounds-enforced-before-callback",
            "automatic-retries-disabled",
        ]),
    ]);
    let transition_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!events.is_empty());
    debug_assert!(!transition_ref.is_empty());
    Ok(Transition {
        transition_ref,
        profile_ref: profile.profile_ref.clone(),
        decision: transition.decision,
        events,
        state: transition.next,
        value,
    })
}

// r[impl molten.fabric_transport.evidence]
pub fn status_readback(
    profile: &Profile,
    state: &TransportState,
    latest_evidence_ref: Option<&str>,
) -> molten_node_host::error::Result<StatusReadback> {
    validate_transport_profile(&profile.profile).map_err(|issues| validation_error("transport profile", &issues))?;
    if let Some(reference) = latest_evidence_ref {
        molten_preserves_shell::validate_content_ref(reference)?;
    }
    let active_protocols =
        count(state.protocols.values().filter(|p| p.phase == ProtocolRegistrationPhase::Active).count())?;
    let draining_protocols =
        count(state.protocols.values().filter(|p| p.phase == ProtocolRegistrationPhase::Draining).count())?;
    let active_sessions = count(state.sessions.values().filter(|session| !session.phase.is_terminal()).count())?;
    let active_streams =
        count(state.sessions.values().flat_map(|s| s.streams.values()).filter(|s| !s.phase.is_terminal()).count())?;
    let inflight_bytes = state.sessions.values().try_fold(0_u64, |total, session| {
        total
            .checked_add(session.inflight_bytes)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("transport status inflight-byte overflow"))
    })?;
    let value = molten_preserves_shell::record(TRANSPORT_STATUS_RECORD, vec![
        molten_preserves_shell::string(TRANSPORT_STATUS_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("adapter-kind", molten_preserves_shell::string(profile.profile.adapter_kind.as_str())),
        field("active-protocols", molten_preserves_shell::u64_value(active_protocols)),
        field("draining-protocols", molten_preserves_shell::u64_value(draining_protocols)),
        field("active-sessions", molten_preserves_shell::u64_value(active_sessions)),
        field("active-streams", molten_preserves_shell::u64_value(active_streams)),
        field("inflight-bytes", molten_preserves_shell::u64_value(inflight_bytes)),
        field("failures", molten_preserves_shell::u64_value(state.counters.failures)),
        field("cancellations", molten_preserves_shell::u64_value(state.counters.cancellations)),
        field("latest-evidence-ref", optional_string(latest_evidence_ref)),
        field("non-claims", strings_value(profile.profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "bounded-aggregate-readback",
            "payloads-excluded",
            "secrets-excluded",
            "transport-identity-is-not-authority",
        ]),
    ]);
    let status_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!status_ref.is_empty());
    debug_assert!(active_protocols.saturating_add(draining_protocols) <= state.protocols.len() as u64);
    Ok(StatusReadback {
        profile_ref: profile.profile_ref.clone(),
        adapter_kind: profile.profile.adapter_kind,
        active_protocols,
        draining_protocols,
        active_sessions,
        active_streams,
        inflight_bytes,
        failures: state.counters.failures,
        cancellations: state.counters.cancellations,
        latest_evidence_ref: latest_evidence_ref.map(str::to_string),
        non_claims: profile.profile.non_claims.clone(),
        status_ref,
        value,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionContext {
    pub(super) service_id: String,
    pub(super) generation: u64,
    pub(super) profile_id: String,
    pub(super) max_frame_bytes: u64,
}
