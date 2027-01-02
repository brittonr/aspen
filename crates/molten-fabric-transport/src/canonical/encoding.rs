use super::*;

/// Read-only host descriptor consumed by [`ExtensionContext::from_host`], breaking any dependency
/// on the root `system_extension` dispatcher while preserving exact profile-binding checks.
pub trait TransportHostDescriptor {
    fn service_id(&self) -> &str;
    fn generation(&self) -> u64;
    fn bound_port_profile(&self, key: &molten_transport_fabric::fabric::FabricPortKey) -> Option<String>;
}

impl ExtensionContext {
    // r[impl molten.fabric_transport.protocol_registration]
    // r[impl molten.fabric_transport.session_streams]
    pub fn from_host<H: TransportHostDescriptor>(host: &H, profile: &Profile) -> molten_node_host::error::Result<Self> {
        let key = molten_transport_fabric::fabric::FabricPortKey {
            port_id: FABRIC_TRANSPORT_PORT_ID.to_string(),
            version: FABRIC_TRANSPORT_PORT_VERSION.to_string(),
        };
        let bound_profile = host.bound_port_profile(&key).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("system extension has no admitted transport port binding")
        })?;
        if bound_profile != profile.profile.profile_id {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "system-extension transport profile substitution denied",
            ));
        }
        debug_assert_eq!(bound_profile, profile.profile.profile_id);
        debug_assert_eq!(key.port_id, FABRIC_TRANSPORT_PORT_ID);
        Ok(Self {
            service_id: host.service_id().to_string(),
            generation: host.generation(),
            profile_id: profile.profile.profile_id.clone(),
            max_frame_bytes: profile.profile.limits.max_frame_bytes,
        })
    }

    #[cfg(test)]
    pub(crate) fn from_test_snapshot(service_id: &str, generation: u64, profile: &Profile) -> Self {
        Self {
            service_id: service_id.to_string(),
            generation,
            profile_id: profile.profile.profile_id.clone(),
            max_frame_bytes: profile.profile.limits.max_frame_bytes,
        }
    }

    pub fn admit_command(
        &self,
        profile: &Profile,
        command: &TransportCommand,
        accounted_bytes: u64,
    ) -> molten_node_host::error::Result<()> {
        if self.profile_id != profile.profile.profile_id {
            return Err(molten_node_host::error::Failure::invalid_harness("transport profile substitution denied"));
        }
        if command.generation() != self.generation {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "transport command uses a stale service generation",
            ));
        }
        let command_service = command_service_id(command);
        if command_service != self.service_id {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "transport command service identity mismatch",
            ));
        }
        if accounted_bytes > self.max_frame_bytes {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "transport command bytes {accounted_bytes} exceed {}",
                self.max_frame_bytes
            )));
        }
        debug_assert_eq!(command_service, self.service_id);
        debug_assert!(accounted_bytes <= self.max_frame_bytes);
        Ok(())
    }
}

pub(super) fn command_service_id(command: &TransportCommand) -> &str {
    match command {
        TransportCommand::Register { descriptor, .. } | TransportCommand::TransferOwnership { descriptor, .. } => {
            &descriptor.service_id
        }
        TransportCommand::BeginDrain { service_id, .. } | TransportCommand::CleanupListener { service_id, .. } => {
            service_id
        }
        TransportCommand::OpenSession { session_id, .. }
        | TransportCommand::OpenStream { session_id, .. }
        | TransportCommand::SendFrame { session_id, .. }
        | TransportCommand::ReceiveFrame { session_id, .. }
        | TransportCommand::AcknowledgeFrame { session_id, .. }
        | TransportCommand::SendDatagram { session_id, .. }
        | TransportCommand::CompleteDatagram { session_id, .. }
        | TransportCommand::GrantCredit { session_id, .. }
        | TransportCommand::HalfCloseStream { session_id, .. }
        | TransportCommand::CloseStream { session_id, .. }
        | TransportCommand::CloseSession { session_id, .. }
        | TransportCommand::FailSession { session_id, .. } => &session_id.service_id,
        TransportCommand::Cancel { target, .. } => match target {
            CancelTarget::Session(session_id) | CancelTarget::Stream { session_id, .. } => &session_id.service_id,
        },
    }
}

pub(super) fn event(event: TransportEvent) -> molten_node_host::error::Result<Event> {
    let value = molten_preserves_shell::record(TRANSPORT_EVENT_RECORD, vec![
        molten_preserves_shell::string(TRANSPORT_EVENT_SCHEMA),
        field("kind", molten_preserves_shell::string(event.kind.as_str())),
        field("operation-id", molten_preserves_shell::string(&event.operation_id)),
        field("protocol-id", molten_preserves_shell::string(&event.protocol_id)),
        field("session-id", optional_string(event.session_id.as_deref())),
        field("stream-id", optional_string(event.stream_id.as_deref())),
        field("generation", molten_preserves_shell::u64_value(event.generation)),
        field("sequence", optional_u64(event.sequence)),
        field("payload-ref", optional_string(event.payload_ref.as_deref())),
        field("payload-bytes", molten_preserves_shell::u64_value(event.payload_bytes)),
        field(
            "transport-identity-ref",
            optional_string(event.peer.as_ref().map(|peer| peer.transport_identity_ref.as_str())),
        ),
        field(
            "membership-ref",
            optional_string(event.peer.as_ref().and_then(|peer| peer.membership_ref.as_deref())),
        ),
        field(
            "application-principal-ref",
            optional_string(event.peer.as_ref().and_then(|peer| peer.application_principal_ref.as_deref())),
        ),
        field(
            "trust-decision-ref",
            optional_string(event.peer.as_ref().and_then(|peer| peer.trust_decision_ref.as_deref())),
        ),
        field(
            "capability-authority-ref",
            optional_string(event.peer.as_ref().and_then(|peer| peer.capability_authority_ref.as_deref())),
        ),
        field(
            "bootstrap-policy-ref",
            optional_string(event.peer.as_ref().and_then(|peer| peer.bootstrap_policy_ref.as_deref())),
        ),
        field("failure", optional_string(event.failure.map(|failure| failure.as_str()))),
        field("delivery", molten_preserves_shell::string(event.delivery.as_str())),
        field("retry", molten_preserves_shell::string(event.retry.as_str())),
        field(
            "terminal",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(event.terminal)),
        ),
        checks(&[
            "opaque-generation-scoped-handles",
            "identity-classes-separated",
            "delivery-semantics-explicit",
            "payload-bytes-excluded",
        ]),
    ]);
    let event_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!event_ref.is_empty());
    debug_assert!(event_ref.starts_with("blake3:"));
    Ok(Event {
        event_ref,
        event,
        value,
    })
}

pub(super) fn profile_value(profile: &TransportProfile) -> preserves::IOValue {
    molten_preserves_shell::record(TRANSPORT_PROFILE_RECORD, vec![
        molten_preserves_shell::string(TRANSPORT_PROFILE_SCHEMA),
        field("profile-id", molten_preserves_shell::string(&profile.profile_id)),
        field("declared-profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("adapter-kind", molten_preserves_shell::string(profile.adapter_kind.as_str())),
        field("capabilities", strings_value(profile.capabilities.iter().map(|capability| capability.as_str()))),
        field("max-listeners", molten_preserves_shell::u64_value(profile.limits.max_listeners)),
        field("max-sessions", molten_preserves_shell::u64_value(profile.limits.max_sessions)),
        field("max-streams-per-session", molten_preserves_shell::u64_value(profile.limits.max_streams_per_session)),
        field("max-frame-bytes", molten_preserves_shell::u64_value(profile.limits.max_frame_bytes)),
        field("max-datagram-bytes", molten_preserves_shell::u64_value(profile.limits.max_datagram_bytes)),
        field("max-queued-events", molten_preserves_shell::u64_value(profile.limits.max_queued_events)),
        field("max-queued-bytes", molten_preserves_shell::u64_value(profile.limits.max_queued_bytes)),
        field("max-inflight-bytes", molten_preserves_shell::u64_value(profile.limits.max_inflight_bytes)),
        field(
            "operation-deadline-ticks",
            molten_preserves_shell::u64_value(profile.limits.operation_deadline_ticks),
        ),
        field("non-claims", strings_value(profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "canonical-adapter-neutral-profile",
            "framing-and-resource-bounds-explicit",
            "capabilities-versioned",
            "delivery-non-claims-complete",
        ]),
    ])
}

pub(super) fn field(name: &str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record("field", vec![molten_preserves_shell::string(name), value])
}

pub(super) fn strings_value<'a>(values: impl Iterator<Item = &'a str>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.map(molten_preserves_shell::string).collect())
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    field("checks", strings_value(values.iter().copied()))
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_string_value(value)
}

pub(super) fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    molten_preserves_shell::optional_u64_value(value)
}

pub(super) fn count_value(value: usize) -> molten_node_host::error::Result<preserves::IOValue> {
    count(value).map(molten_preserves_shell::u64_value)
}

pub(super) fn count(value: usize) -> molten_node_host::error::Result<u64> {
    u64::try_from(value)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("transport collection count overflow"))
}

pub(super) fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} validation denied: {issues:?}"))
}
