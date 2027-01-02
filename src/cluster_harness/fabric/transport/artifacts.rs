use super::*;

pub(super) fn prepare_run_directory(run_directory: &std::path::Path, force: bool) -> crate::failures::Result<()> {
    if run_directory.exists() {
        if !force {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "distinct-process run directory already exists: {}",
                run_directory.display()
            )));
        }
        std::fs::remove_dir_all(run_directory).map_err(crate::failures::Failure::from)?;
    }
    std::fs::create_dir_all(run_directory).map_err(crate::failures::Failure::from)
}

pub(super) fn validate_child_directory(run_directory: &std::path::Path) -> crate::failures::Result<()> {
    if !run_directory.is_dir() {
        return Err(crate::failures::Failure::invalid_harness(
            "distinct-process child requires an existing run directory",
        ));
    }
    Ok(())
}

pub(super) fn wait_for_handoff(
    child: &mut ReapingChild,
    handoff_path: &std::path::Path,
    timeout: std::time::Duration,
) -> crate::failures::Result<()> {
    let mut deadline = crate::fabric_time::SupervisionDeadline::after(timeout)?;
    loop {
        if handoff_path.is_file() {
            debug_assert!(!timeout.is_zero());
            debug_assert!(!child.finished);
            return Ok(());
        }
        if let Some(status) = child.try_wait()? {
            child.finished = true;
            return Err(crate::failures::Failure::invalid_harness(format!(
                "listener exited before endpoint handoff with {status}"
            )));
        }
        if deadline.is_expired()? {
            return Err(crate::failures::Failure::invalid_harness(
                "listener did not publish endpoint handoff before timeout",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(CHILD_POLL_INTERVAL_MS));
    }
}

pub(super) fn fixture_profile() -> crate::failures::Result<Profile> {
    profile(&TransportProfile {
        schema: TRANSPORT_PROFILE_SCHEMA.to_string(),
        profile_id: "iroh-distinct-process-v1".to_string(),
        profile_ref: PROFILE_REF.to_string(),
        adapter_kind: TransportAdapterKind::IrohLive,
        capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
        ],
        limits: TransportLimits {
            max_listeners: PROFILE_LIMIT,
            max_sessions: PROFILE_LIMIT,
            max_streams_per_session: PROFILE_LIMIT,
            max_frame_bytes: FRAME_LIMIT,
            max_datagram_bytes: DATAGRAM_LIMIT,
            max_queued_events: PROFILE_LIMIT,
            max_queued_bytes: QUEUE_LIMIT,
            max_inflight_bytes: INFLIGHT_LIMIT,
            operation_deadline_ticks: DEADLINE_WINDOW,
        },
        non_claims: REQUIRED_TRANSPORT_NON_CLAIMS.to_vec(),
    })
}

pub(super) fn fixture_protocol() -> ProtocolDescriptor {
    ProtocolDescriptor {
        schema: TRANSPORT_PROTOCOL_SCHEMA.to_string(),
        protocol_id: "distinct-process-echo".to_string(),
        version: "v1".to_string(),
        alpn: "molten/distinct-process-echo/1".to_string(),
        extension_id: "distinct-process-extension".to_string(),
        service_id: "distinct-process-service".to_string(),
        generation: GENERATION,
        max_listeners: 1,
        requested_capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
        ],
        framing: FramingProfile {
            profile_id: "length-prefixed-blake3-v1".to_string(),
            profile_ref: FRAMING_REF.to_string(),
            max_frame_bytes: FRAME_LIMIT,
            length_prefix_bytes: LENGTH_PREFIX_BYTES,
            payload_hash_required: true,
        },
        cleanup_policy: ListenerCleanupPolicy::BoundedDrain {
            grace_ticks: DEADLINE_WINDOW,
        },
        registration_authority_ref: AUTHORITY_REF.to_string(),
        profile_ref: PROFILE_REF.to_string(),
    }
}

pub(super) fn fixture_disclosure() -> EndpointDisclosurePolicy {
    EndpointDisclosurePolicy {
        explicit_handoff_classes: vec![EndpointLocatorClass::Ip],
        default_readback_redacted: true,
    }
}

pub(super) fn fixture_validity() -> EndpointValidityCohort {
    EndpointValidityCohort {
        cohort_ref: VALIDITY_REF.to_string(),
        not_before_tick: VALID_FROM_TICK,
        expires_at_tick: VALID_UNTIL_TICK,
    }
}

pub(super) fn fixture_capability(secret_byte: u8, capability_ref: &str) -> crate::failures::Result<EndpointCapability> {
    EndpointCapability::from_secret_bytes([secret_byte; IROH_SECRET_KEY_BYTES_LOCAL], capability_ref.to_string())
}

pub(super) fn expected_binding(endpoint: &Endpoint) -> ExpectedEndpointBinding {
    let descriptor = &endpoint.descriptor;
    ExpectedEndpointBinding {
        profile_id: descriptor.profile_id.clone(),
        profile_ref: descriptor.profile_ref.clone(),
        protocol_id: descriptor.protocol_id.clone(),
        protocol_version: descriptor.protocol_version.clone(),
        alpn: descriptor.alpn.clone(),
        extension_id: descriptor.extension_id.clone(),
        service_id: descriptor.service_id.clone(),
        generation: descriptor.generation,
        public_endpoint_identity: descriptor.public_endpoint_identity.clone(),
        listener_identity_ref: descriptor.listener_identity_ref.clone(),
        peer_context_ref: descriptor.expected_peer_context_ref.clone(),
        observed_tick: OBSERVED_TICK,
    }
}

pub(super) fn validate_fixture_endpoint(endpoint: &Endpoint) -> crate::failures::Result<()> {
    validate_cross_process_endpoint(&fixture_profile()?.profile, &fixture_protocol(), &endpoint.descriptor)
        .map_err(|issues| crate::failures::Failure::invalid_harness(format!("fixture endpoint denied: {issues:?}")))
}

pub(super) struct ParticipantInput<'a> {
    pub(super) role: EndpointParticipantRole,
    pub(super) invocation_ref: &'a str,
    pub(super) frame: &'a FrameEvidence,
    pub(super) endpoint_cleanup_ref: &'a str,
    pub(super) drain_reason: Option<ListenerDrainReason>,
    pub(super) profile: &'a TransportProfile,
    pub(super) protocol: &'a ProtocolDescriptor,
    pub(super) handoff_ref: &'a str,
}

pub(super) const PARTICIPANT_CHECKS: [&str; 4] = [
    "canonical-frame-observed",
    "terminal-cleanup-observed",
    "payload-bytes-excluded",
    "runtime-handles-excluded",
];

pub(super) fn participant_artifact(input: ParticipantInput<'_>) -> crate::failures::Result<ParticipantArtifact> {
    for reference in [input.invocation_ref, input.endpoint_cleanup_ref, input.handoff_ref] {
        crate::codec::validate_content_ref(reference)?;
    }
    let drain_reason = input.drain_reason.map_or(NOT_APPLICABLE, ListenerDrainReason::as_str);
    let value = crate::codec::record("fabric-transport-participant-terminal-v1", vec![
        crate::codec::string(PARTICIPANT_SCHEMA),
        crate::codec::string(PASS_DECISION),
        crate::codec::string(input.role.as_str()),
        crate::codec::string(input.invocation_ref),
        crate::codec::string(&input.frame.descriptor_ref),
        crate::codec::string(input.handoff_ref),
        crate::codec::string(&input.profile.profile_id),
        crate::codec::string(&input.protocol.protocol_id),
        crate::codec::string(&input.protocol.alpn),
        crate::codec::string(&input.protocol.service_id),
        crate::codec::u64_value(input.protocol.generation),
        crate::codec::string(&input.frame.request_ref),
        crate::codec::string(&input.frame.payload_ref),
        crate::codec::string(&input.frame.acknowledgement_ref),
        crate::codec::string(&input.frame.remote_transport_identity_ref),
        crate::codec::u64_value(input.frame.payload_bytes),
        crate::codec::string(input.frame.delivery.as_str()),
        crate::codec::string(input.frame.retry.as_str()),
        crate::codec::u64_value(input.frame.automatic_retry_count),
        crate::codec::string(&input.frame.cleanup_evidence_ref),
        crate::codec::string(input.endpoint_cleanup_ref),
        crate::codec::string(drain_reason),
        strings_value(input.profile.non_claims.iter().map(|claim| claim.as_str())),
        checks(&PARTICIPANT_CHECKS),
    ]);
    let artifact_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!artifact_ref.is_empty());
    debug_assert!(!input.frame.descriptor_ref.is_empty());
    Ok(ParticipantArtifact {
        role: input.role,
        invocation_ref: input.invocation_ref.to_string(),
        descriptor_ref: input.frame.descriptor_ref.clone(),
        handoff_ref: input.handoff_ref.to_string(),
        profile_id: input.profile.profile_id.clone(),
        protocol_id: input.protocol.protocol_id.clone(),
        alpn: input.protocol.alpn.clone(),
        service_id: input.protocol.service_id.clone(),
        generation: input.protocol.generation,
        request_ref: input.frame.request_ref.clone(),
        payload_ref: input.frame.payload_ref.clone(),
        acknowledgement_ref: input.frame.acknowledgement_ref.clone(),
        remote_transport_identity_ref: input.frame.remote_transport_identity_ref.clone(),
        payload_bytes: input.frame.payload_bytes,
        delivery: input.frame.delivery,
        retry: input.frame.retry,
        automatic_retry_count: input.frame.automatic_retry_count,
        session_cleanup_ref: input.frame.cleanup_evidence_ref.clone(),
        endpoint_cleanup_ref: input.endpoint_cleanup_ref.to_string(),
        drain_reason: drain_reason.to_string(),
        value,
        artifact_ref,
    })
}

pub(super) fn start_artifact(
    role: EndpointParticipantRole,
    invocation_ref: &str,
) -> crate::failures::Result<StartArtifact> {
    crate::codec::validate_content_ref(invocation_ref)?;
    let command_profile_ref = command_profile_ref(role.as_str());
    let value = crate::codec::record("fabric-transport-child-start-v1", vec![
        crate::codec::string(START_SCHEMA),
        crate::codec::string(role.as_str()),
        crate::codec::string(invocation_ref),
        crate::codec::string(&command_profile_ref),
        crate::codec::true_value(),
        checks(&["parent-observed-start", "raw-process-id-excluded"]),
    ]);
    let artifact_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!artifact_ref.is_empty());
    debug_assert!(!command_profile_ref.is_empty());
    Ok(StartArtifact {
        role,
        invocation_ref: invocation_ref.to_string(),
        command_profile_ref,
        parent_observed: true,
        value,
        artifact_ref,
    })
}

#[derive(Clone, Copy)]
pub(super) struct CleanupChecks {
    pub(super) is_listener_exited: bool,
    pub(super) is_client_exited: bool,
    pub(super) has_no_orphans: bool,
}

pub(super) fn cleanup_artifact(
    listener: &ParticipantArtifact,
    client: &ParticipantArtifact,
    state: CleanupChecks,
) -> crate::failures::Result<CleanupArtifact> {
    let value = crate::codec::record("fabric-transport-distinct-cleanup-v1", vec![
        crate::codec::string(CLEANUP_SCHEMA),
        crate::codec::string(&listener.artifact_ref),
        crate::codec::string(&client.artifact_ref),
        crate::codec::string(&listener.endpoint_cleanup_ref),
        crate::codec::string(&client.endpoint_cleanup_ref),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(state.is_listener_exited)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(state.is_client_exited)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(state.has_no_orphans)),
        checks(&[
            "listener-reaped",
            "client-reaped",
            "no-orphaned-children",
            "cleanup-refs-bound",
        ]),
    ]);
    let artifact_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!artifact_ref.is_empty());
    debug_assert_ne!(listener.role, client.role);
    Ok(CleanupArtifact {
        listener_terminal_ref: listener.artifact_ref.clone(),
        client_terminal_ref: client.artifact_ref.clone(),
        listener_cleanup_ref: listener.endpoint_cleanup_ref.clone(),
        client_cleanup_ref: client.endpoint_cleanup_ref.clone(),
        listener_exited: state.is_listener_exited,
        client_exited: state.is_client_exited,
        no_orphans: state.has_no_orphans,
        value,
        artifact_ref,
    })
}
