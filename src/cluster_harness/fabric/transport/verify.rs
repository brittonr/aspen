use super::*;

#[derive(Clone, Copy)]
pub(super) struct RunArtifacts<'a> {
    pub(super) listener_start: &'a StartArtifact,
    pub(super) client_start: &'a StartArtifact,
    pub(super) listener: &'a ParticipantArtifact,
    pub(super) client: &'a ParticipantArtifact,
    pub(super) cleanup: &'a CleanupArtifact,
}

pub(super) fn assessment_input(
    artifacts: RunArtifacts<'_>,
    child_handles_distinct: bool,
) -> DistinctProcessTransportEvidenceInput {
    DistinctProcessTransportEvidenceInput {
        listener: participant_evidence(artifacts.listener_start, artifacts.listener, artifacts.cleanup.listener_exited),
        client: participant_evidence(artifacts.client_start, artifacts.client, artifacts.cleanup.client_exited),
        handoff_ref: artifacts.listener.handoff_ref.clone(),
        child_handles_distinct,
        handoff_observed_before_client_start: true,
        cleanup_succeeded: artifacts.cleanup.listener_exited
            && artifacts.cleanup.client_exited
            && artifacts.cleanup.no_orphans,
        same_process_loopback: false,
        child_only_separation_claim: false,
        default_readback_redacted: true,
        payloads_excluded: true,
        accepted_sessions: GENERATION,
        max_sessions: PROFILE_LIMIT,
        exchanged_bytes: artifacts.listener.payload_bytes,
        max_frame_bytes: FRAME_LIMIT,
    }
}

pub(super) fn participant_evidence(
    start: &StartArtifact,
    participant: &ParticipantArtifact,
    exited: bool,
) -> DistinctProcessParticipantEvidence {
    let expected_command_profile_ref = command_profile_ref(participant.role.as_str());
    debug_assert!(!expected_command_profile_ref.is_empty());
    debug_assert!(!participant.artifact_ref.is_empty());
    let is_parent_observed_start = start.parent_observed
        && start.role == participant.role
        && start.invocation_ref == participant.invocation_ref
        && start.command_profile_ref == expected_command_profile_ref;
    DistinctProcessParticipantEvidence {
        role: participant.role,
        invocation_ref: participant.invocation_ref.clone(),
        parent_start_ref: start.artifact_ref.clone(),
        terminal_ref: participant.artifact_ref.clone(),
        cleanup_ref: participant.endpoint_cleanup_ref.clone(),
        descriptor_ref: participant.descriptor_ref.clone(),
        profile_id: participant.profile_id.clone(),
        protocol_id: participant.protocol_id.clone(),
        alpn: participant.alpn.clone(),
        service_id: participant.service_id.clone(),
        generation: participant.generation,
        request_ref: participant.request_ref.clone(),
        payload_ref: participant.payload_ref.clone(),
        acknowledgement_ref: participant.acknowledgement_ref.clone(),
        parent_observed_start: is_parent_observed_start,
        parent_observed_terminal: true,
        parent_observed_exit: exited,
        automatic_retry_count: participant.automatic_retry_count,
    }
}

pub(super) fn parent_run_value(
    artifacts: RunArtifacts<'_>,
    input: &DistinctProcessTransportEvidenceInput,
    assessment: &DistinctProcessTransportAssessment,
) -> crate::failures::Result<preserves::IOValue> {
    if artifacts.listener.handoff_ref != artifacts.client.handoff_ref {
        return Err(crate::failures::Failure::invalid_harness("participant handoff refs do not match"));
    }
    if artifacts.listener.drain_reason == NOT_APPLICABLE || artifacts.client.drain_reason != NOT_APPLICABLE {
        return Err(crate::failures::Failure::invalid_harness(
            "participant drain reason does not match its listener/client role",
        ));
    }
    debug_assert_eq!(artifacts.listener.handoff_ref, artifacts.client.handoff_ref);
    debug_assert_ne!(artifacts.listener.drain_reason, NOT_APPLICABLE);
    let decision = if assessment.admitted {
        PASS_DECISION
    } else {
        DENY_DECISION
    };
    Ok(crate::codec::record("fabric-transport-distinct-process-run-v1", vec![
        crate::codec::string(RUN_SCHEMA),
        crate::codec::string(decision),
        crate::codec::string(&artifacts.listener_start.artifact_ref),
        crate::codec::string(&artifacts.client_start.artifact_ref),
        crate::codec::string(&artifacts.listener.artifact_ref),
        crate::codec::string(&artifacts.client.artifact_ref),
        crate::codec::string(&artifacts.cleanup.artifact_ref),
        crate::codec::string(&artifacts.listener.handoff_ref),
        crate::codec::string(&artifacts.listener.descriptor_ref),
        crate::codec::string(&artifacts.listener.profile_id),
        crate::codec::string(&artifacts.listener.protocol_id),
        crate::codec::string(&artifacts.listener.alpn),
        crate::codec::string(&artifacts.listener.service_id),
        crate::codec::u64_value(artifacts.listener.generation),
        crate::codec::string(&artifacts.listener.request_ref),
        crate::codec::string(&artifacts.listener.payload_ref),
        crate::codec::string(&artifacts.listener.acknowledgement_ref),
        crate::codec::u64_value(input.accepted_sessions),
        crate::codec::u64_value(input.max_sessions),
        crate::codec::u64_value(input.exchanged_bytes),
        crate::codec::u64_value(input.max_frame_bytes),
        strings_value(REQUIRED_TRANSPORT_NON_CLAIMS.iter().map(|claim| claim.as_str())),
        strings_value(assessment.issues.iter().map(|issue| issue.code())),
        checks(&[
            "parent-observed-distinct-child-handles",
            "handoff-precedes-client-start",
            "participant-bindings-match",
            "terminal-cleanup-and-exits-observed",
            "same-process-loopback-insufficient",
            "connectivity-only-non-claims",
        ]),
    ]))
}

#[derive(Clone, Copy)]
pub(super) struct VerificationValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) index_ref: &'a str,
    pub(super) parent_ref: &'a str,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn verification_value(input: VerificationValueInput<'_>) -> preserves::IOValue {
    crate::codec::record("fabric-transport-distinct-process-verification-v1", vec![
        crate::codec::string(VERIFICATION_SCHEMA),
        crate::codec::string(input.decision),
        crate::codec::string(input.index_ref),
        crate::codec::string(input.parent_ref),
        strings_value(input.diagnostics.iter().map(String::as_str)),
        checks(&[
            "offline-canonical-artifact-verification",
            "fixed-run-directory-membership",
            "child-only-claims-denied",
        ]),
    ])
}

pub(super) fn failure_value(error_ref: &str) -> preserves::IOValue {
    crate::codec::record("fabric-transport-distinct-process-failure-v1", vec![
        crate::codec::string("molten.fabric.transport.distinct-process-failure.v1"),
        crate::codec::string(DENY_DECISION),
        crate::codec::string("execution-error"),
        crate::codec::string(error_ref),
        strings_value(REQUIRED_TRANSPORT_NON_CLAIMS.iter().map(|claim| claim.as_str())),
        checks(&[
            "raw-error-excluded",
            "owned-child-lifetimes-scope-bound",
            "cleanup-success-not-claimed",
            "failure-does-not-establish-process-separation",
        ]),
    ])
}

pub(super) fn read_participant(path: &std::path::Path) -> crate::failures::Result<ParticipantArtifact> {
    let value = read_preserves(path)?;
    let fields = simple_record(&value, "fabric-transport-participant-terminal-v1", PARTICIPANT_FIELD_COUNT)?;
    let mut fields = fields.as_slice().iter();
    require_schema(next(&mut fields, "participant schema")?, PARTICIPANT_SCHEMA)?;
    require_decision(next(&mut fields, "participant decision")?)?;
    let role = parse_role(&required_string(next(&mut fields, "participant role")?, "participant role")?)?;
    let invocation_ref = required_ref(next(&mut fields, "invocation ref")?, "invocation ref")?;
    let descriptor_ref = required_ref(next(&mut fields, "descriptor ref")?, "descriptor ref")?;
    let handoff_ref = required_ref(next(&mut fields, "handoff ref")?, "handoff ref")?;
    let profile_id = required_string(next(&mut fields, "profile id")?, "profile id")?;
    let protocol_id = required_string(next(&mut fields, "protocol id")?, "protocol id")?;
    let alpn = required_string(next(&mut fields, "ALPN")?, "ALPN")?;
    let service_id = required_string(next(&mut fields, "service id")?, "service id")?;
    let generation = required_u64(next(&mut fields, "generation")?, "generation")?;
    let request_ref = required_ref(next(&mut fields, "request ref")?, "request ref")?;
    let payload_ref = required_ref(next(&mut fields, "payload ref")?, "payload ref")?;
    let acknowledgement_ref = required_ref(next(&mut fields, "ack ref")?, "ack ref")?;
    let remote_transport_identity_ref = required_ref(next(&mut fields, "remote ref")?, "remote ref")?;
    let payload_bytes = required_u64(next(&mut fields, "payload bytes")?, "payload bytes")?;
    let delivery = parse_delivery(&required_string(next(&mut fields, "delivery")?, "delivery")?)?;
    let retry = parse_retry(&required_string(next(&mut fields, "retry")?, "retry")?)?;
    let automatic_retry_count = required_u64(next(&mut fields, "retry count")?, "retry count")?;
    let session_cleanup_ref = required_ref(next(&mut fields, "session cleanup")?, "session cleanup")?;
    let endpoint_cleanup_ref = required_ref(next(&mut fields, "endpoint cleanup")?, "endpoint cleanup")?;
    let drain_reason = required_string(next(&mut fields, "drain reason")?, "drain reason")?;
    let _non_claims = next(&mut fields, "non-claims")?;
    let _checks = next(&mut fields, "checks")?;
    let artifact_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(fields.next().is_none());
    debug_assert!(!artifact_ref.is_empty());
    Ok(ParticipantArtifact {
        role,
        invocation_ref,
        descriptor_ref,
        handoff_ref,
        profile_id,
        protocol_id,
        alpn,
        service_id,
        generation,
        request_ref,
        payload_ref,
        acknowledgement_ref,
        remote_transport_identity_ref,
        payload_bytes,
        delivery,
        retry,
        automatic_retry_count,
        session_cleanup_ref,
        endpoint_cleanup_ref,
        drain_reason,
        value,
        artifact_ref,
    })
}

pub(super) fn read_start(path: &std::path::Path) -> crate::failures::Result<StartArtifact> {
    let value = read_preserves(path)?;
    let fields = simple_record(&value, "fabric-transport-child-start-v1", START_FIELD_COUNT)?;
    let mut fields = fields.as_slice().iter();
    require_schema(next(&mut fields, "start schema")?, START_SCHEMA)?;
    let role = parse_role(&required_string(next(&mut fields, "start role")?, "start role")?)?;
    let invocation_ref = required_ref(next(&mut fields, "start invocation")?, "start invocation")?;
    let command_profile_ref = required_ref(next(&mut fields, "command profile")?, "command profile")?;
    let is_parent_observed = required_bool(next(&mut fields, "parent observed")?, "parent observed")?;
    let _checks = next(&mut fields, "start checks")?;
    let artifact_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(fields.next().is_none());
    debug_assert!(!artifact_ref.is_empty());
    Ok(StartArtifact {
        role,
        invocation_ref,
        command_profile_ref,
        parent_observed: is_parent_observed,
        value,
        artifact_ref,
    })
}

pub(super) fn read_cleanup(path: &std::path::Path) -> crate::failures::Result<CleanupArtifact> {
    let value = read_preserves(path)?;
    let fields = simple_record(&value, "fabric-transport-distinct-cleanup-v1", CLEANUP_FIELD_COUNT)?;
    let mut fields = fields.as_slice().iter();
    require_schema(next(&mut fields, "cleanup schema")?, CLEANUP_SCHEMA)?;
    let listener_terminal_ref = required_ref(next(&mut fields, "listener terminal")?, "listener terminal")?;
    let client_terminal_ref = required_ref(next(&mut fields, "client terminal")?, "client terminal")?;
    let listener_cleanup_ref = required_ref(next(&mut fields, "listener cleanup")?, "listener cleanup")?;
    let client_cleanup_ref = required_ref(next(&mut fields, "client cleanup")?, "client cleanup")?;
    let is_listener_exited = required_bool(next(&mut fields, "listener exited")?, "listener exited")?;
    let is_client_exited = required_bool(next(&mut fields, "client exited")?, "client exited")?;
    let is_no_orphans = required_bool(next(&mut fields, "no orphans")?, "no orphans")?;
    let _checks = next(&mut fields, "cleanup checks")?;
    let artifact_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(fields.next().is_none());
    debug_assert!(!artifact_ref.is_empty());
    Ok(CleanupArtifact {
        listener_terminal_ref,
        client_terminal_ref,
        listener_cleanup_ref,
        client_cleanup_ref,
        listener_exited: is_listener_exited,
        client_exited: is_client_exited,
        no_orphans: is_no_orphans,
        value,
        artifact_ref,
    })
}

pub(super) fn read_endpoint_handoff(path: &std::path::Path) -> crate::failures::Result<Endpoint> {
    parse_endpoint(&read_preserves(path)?)
}

pub(super) fn read_preserves(path: &std::path::Path) -> crate::failures::Result<preserves::IOValue> {
    ensure_regular_file(path)?;
    let bytes = std::fs::read(path).map_err(crate::failures::Failure::from)?;
    crate::codec::parse_canonical_bytes(&bytes)
}

pub(super) fn write_preserves(path: &std::path::Path, value: &preserves::IOValue) -> crate::failures::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
    }
    let bytes = crate::codec::canonical_bytes(value)?;
    std::fs::write(path, bytes).map_err(crate::failures::Failure::from)
}
