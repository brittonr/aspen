use super::*;

impl ExtensionContext {
    // r[impl molten.fabric_transport.protocol_registration]
    // r[impl molten.fabric_transport.session_streams]
    pub fn from_host<E: SystemExtensionExecutor>(
        host: &crate::system_extension::Dispatcher<E>,
        profile: &Profile,
    ) -> crate::failures::Result<Self> {
        let key = crate::fabric::FabricPortKey {
            port_id: FABRIC_TRANSPORT_PORT_ID.to_string(),
            version: FABRIC_TRANSPORT_PORT_VERSION.to_string(),
        };
        let binding = host.manifest().binding_for(&key).ok_or_else(|| {
            crate::failures::Failure::invalid_harness("system extension has no admitted transport port binding")
        })?;
        if binding.binding.implementation_profile != profile.profile.profile_id {
            return Err(crate::failures::Failure::invalid_harness(
                "system-extension transport profile substitution denied",
            ));
        }
        Ok(Self {
            service_id: host.manifest().manifest().service_id.clone(),
            generation: host.state().generation.get(),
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
    ) -> crate::failures::Result<()> {
        if self.profile_id != profile.profile.profile_id {
            return Err(crate::failures::Failure::invalid_harness("transport profile substitution denied"));
        }
        if command.generation() != self.generation {
            return Err(crate::failures::Failure::invalid_harness("transport command uses a stale service generation"));
        }
        let command_service = command_service_id(command);
        if command_service != self.service_id {
            return Err(crate::failures::Failure::invalid_harness("transport command service identity mismatch"));
        }
        if accounted_bytes > self.max_frame_bytes {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "transport command bytes {accounted_bytes} exceed {}",
                self.max_frame_bytes
            )));
        }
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

pub(super) fn event(event: TransportEvent) -> crate::failures::Result<Event> {
    let value = crate::codec::record(TRANSPORT_EVENT_RECORD, vec![
        crate::codec::string(TRANSPORT_EVENT_SCHEMA),
        field("kind", crate::codec::string(event.kind.as_str())),
        field("operation-id", crate::codec::string(&event.operation_id)),
        field("protocol-id", crate::codec::string(&event.protocol_id)),
        field("session-id", optional_string(event.session_id.as_deref())),
        field("stream-id", optional_string(event.stream_id.as_deref())),
        field("generation", crate::codec::u64_value(event.generation)),
        field("sequence", optional_u64(event.sequence)),
        field("payload-ref", optional_string(event.payload_ref.as_deref())),
        field("payload-bytes", crate::codec::u64_value(event.payload_bytes)),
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
        field("delivery", crate::codec::string(event.delivery.as_str())),
        field("retry", crate::codec::string(event.retry.as_str())),
        field("terminal", crate::codec::bool_value(event.terminal)),
        checks(&[
            "opaque-generation-scoped-handles",
            "identity-classes-separated",
            "delivery-semantics-explicit",
            "payload-bytes-excluded",
        ]),
    ]);
    let event_ref = crate::codec::canonical_hash(&value)?;
    Ok(Event {
        event_ref,
        event,
        value,
    })
}

pub(super) fn profile_value(profile: &TransportProfile) -> preserves::IOValue {
    crate::codec::record(TRANSPORT_PROFILE_RECORD, vec![
        crate::codec::string(TRANSPORT_PROFILE_SCHEMA),
        field("profile-id", crate::codec::string(&profile.profile_id)),
        field("declared-profile-ref", crate::codec::string(&profile.profile_ref)),
        field("adapter-kind", crate::codec::string(profile.adapter_kind.as_str())),
        field("capabilities", strings_value(profile.capabilities.iter().map(|capability| capability.as_str()))),
        field("max-listeners", crate::codec::u64_value(profile.limits.max_listeners)),
        field("max-sessions", crate::codec::u64_value(profile.limits.max_sessions)),
        field("max-streams-per-session", crate::codec::u64_value(profile.limits.max_streams_per_session)),
        field("max-frame-bytes", crate::codec::u64_value(profile.limits.max_frame_bytes)),
        field("max-datagram-bytes", crate::codec::u64_value(profile.limits.max_datagram_bytes)),
        field("max-queued-events", crate::codec::u64_value(profile.limits.max_queued_events)),
        field("max-queued-bytes", crate::codec::u64_value(profile.limits.max_queued_bytes)),
        field("max-inflight-bytes", crate::codec::u64_value(profile.limits.max_inflight_bytes)),
        field("operation-deadline-ticks", crate::codec::u64_value(profile.limits.operation_deadline_ticks)),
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
    crate::codec::record("field", vec![crate::codec::string(name), value])
}

pub(super) fn strings_value<'a>(values: impl Iterator<Item = &'a str>) -> preserves::IOValue {
    crate::codec::sequence(values.map(crate::codec::string).collect())
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    field("checks", strings_value(values.iter().copied()))
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::string(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::u64_value(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn count_value(value: usize) -> crate::failures::Result<preserves::IOValue> {
    count(value).map(crate::codec::u64_value)
}

pub(super) fn count(value: usize) -> crate::failures::Result<u64> {
    u64::try_from(value).map_err(|_| crate::failures::Failure::invalid_harness("transport collection count overflow"))
}

pub(super) fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("{label} validation denied: {issues:?}"))
}
