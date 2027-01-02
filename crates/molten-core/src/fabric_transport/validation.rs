use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportIssue {
    ProfileSchemaMismatch,
    ProtocolSchemaMismatch,
    EmptyField(&'static str),
    MalformedField(&'static str),
    MalformedContentRef(&'static str),
    ZeroLimit(&'static str),
    DuplicateValue(&'static str),
    MissingCapability(TransportCapability),
    UnsupportedCapability(TransportCapability),
    MissingNonClaim(TransportNonClaim),
    ProfileMismatch,
    FramingBoundExceedsProfile,
    ListenerLimitExceeded,
    SessionLimitExceeded,
    StreamLimitExceeded,
    FrameLimitExceeded { actual: u64, maximum: u64 },
    DatagramLimitExceeded { actual: u64, maximum: u64 },
    QueueEventLimitExceeded,
    QueueByteLimitExceeded,
    InflightByteLimitExceeded,
    DeadlineExpired,
    DeadlineTooLarge,
    UnknownProtocol,
    DuplicateProtocol,
    ConflictingProtocolIdentity,
    ProtocolDraining,
    ProtocolNotDraining,
    StaleGeneration { active: u64, requested: u64 },
    GenerationDidNotAdvance,
    ServiceIdentityMismatch,
    ExtensionIdentityMismatch,
    RegistrationAuthorityMismatch,
    CleanupEvidenceRequired,
    ActiveSessionsRemain,
    UnknownSession,
    SessionTerminal(SessionPhase),
    UnknownStream,
    StreamTerminal(StreamPhase),
    WrongGenerationHandle,
    HandleServiceMismatch,
    DuplicateHandle,
    TransportIdentityWithoutServiceAuthority,
    StreamDirectionUnsupported,
    SendDirectionClosed,
    ReceiveDirectionClosed,
    SequenceMismatch { expected: u64, actual: u64 },
    CreditOverflow,
    CounterOverflow,
    PayloadRefMismatch,
    EmptyPayload,
    InvalidAcknowledgement,
    CollectionLimitExceeded,
}

pub fn validate_transport_profile(profile: &TransportProfile) -> Result<(), Vec<TransportIssue>> {
    let mut issues = Vec::new();
    if profile.schema != TRANSPORT_PROFILE_SCHEMA {
        issues.push(TransportIssue::ProfileSchemaMismatch);
    }
    validate_token(crate::shared::FieldTag("profile-id"), &profile.profile_id, &mut issues);
    validate_ref(crate::shared::FieldTag("profile-ref"), &profile.profile_ref, &mut issues);
    validate_unique("capabilities", &profile.capabilities, &mut issues);
    validate_unique("non-claims", &profile.non_claims, &mut issues);
    if !profile.capabilities.contains(&TransportCapability::BidirectionalStreams) {
        issues.push(TransportIssue::MissingCapability(TransportCapability::BidirectionalStreams));
    }
    issues.extend(
        REQUIRED_TRANSPORT_NON_CLAIMS
            .into_iter()
            .filter(|required| !profile.non_claims.contains(required))
            .map(TransportIssue::MissingNonClaim),
    );
    validate_limits(&profile.limits, &mut issues);
    debug_assert!(!issues.is_empty() || profile.schema == TRANSPORT_PROFILE_SCHEMA);
    debug_assert!(!issues.is_empty() || profile.capabilities.contains(&TransportCapability::BidirectionalStreams));
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

pub fn validate_protocol_descriptor(
    profile: &TransportProfile,
    descriptor: &ProtocolDescriptor,
) -> Result<(), Vec<TransportIssue>> {
    let mut issues = validate_transport_profile(profile).err().unwrap_or_default();
    if descriptor.schema != TRANSPORT_PROTOCOL_SCHEMA {
        issues.push(TransportIssue::ProtocolSchemaMismatch);
    }
    validate_token(crate::shared::FieldTag("protocol-id"), &descriptor.protocol_id, &mut issues);
    validate_token(crate::shared::FieldTag("protocol-version"), &descriptor.version, &mut issues);
    validate_alpn(&descriptor.alpn, &mut issues);
    validate_token(crate::shared::FieldTag("extension-id"), &descriptor.extension_id, &mut issues);
    validate_token(crate::shared::FieldTag("service-id"), &descriptor.service_id, &mut issues);
    validate_positive("generation", descriptor.generation, &mut issues);
    validate_positive("listener-limit", descriptor.max_listeners, &mut issues);
    validate_unique("requested-capabilities", &descriptor.requested_capabilities, &mut issues);
    validate_ref(
        crate::shared::FieldTag("registration-authority-ref"),
        &descriptor.registration_authority_ref,
        &mut issues,
    );
    validate_ref(crate::shared::FieldTag("descriptor-profile-ref"), &descriptor.profile_ref, &mut issues);
    if descriptor.profile_ref != profile.profile_ref {
        issues.push(TransportIssue::ProfileMismatch);
    }
    if descriptor.max_listeners > profile.limits.max_listeners {
        issues.push(TransportIssue::ListenerLimitExceeded);
    }
    for capability in &descriptor.requested_capabilities {
        if !profile.capabilities.contains(capability) {
            issues.push(TransportIssue::UnsupportedCapability(*capability));
        }
    }
    validate_framing(profile, &descriptor.framing, &mut issues);
    match descriptor.cleanup_policy {
        ListenerCleanupPolicy::Immediate => {}
        ListenerCleanupPolicy::BoundedDrain { grace_ticks } => {
            validate_positive("cleanup-grace-ticks", grace_ticks, &mut issues);
        }
    }
    debug_assert!(!issues.is_empty() || descriptor.schema == TRANSPORT_PROTOCOL_SCHEMA);
    debug_assert!(!issues.is_empty() || descriptor.profile_ref == profile.profile_ref);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

/// Declared and actual content references compared during outer-frame validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OuterFrameRefs<'a> {
    pub declared_ref: &'a str,
    pub actual_ref: &'a str,
}

pub fn validate_outer_frame(
    profile: &TransportProfile,
    refs: OuterFrameRefs<'_>,
    actual_bytes: u64,
) -> Result<OuterFrameObservation, Vec<TransportIssue>> {
    let mut issues = validate_transport_profile(profile).err().unwrap_or_default();
    validate_ref(crate::shared::FieldTag("declared-payload-ref"), refs.declared_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("actual-payload-ref"), refs.actual_ref, &mut issues);
    if refs.declared_ref != refs.actual_ref {
        issues.push(TransportIssue::PayloadRefMismatch);
    }
    if actual_bytes == 0 {
        issues.push(TransportIssue::EmptyPayload);
    }
    if actual_bytes > profile.limits.max_frame_bytes {
        issues.push(TransportIssue::FrameLimitExceeded {
            actual: actual_bytes,
            maximum: profile.limits.max_frame_bytes,
        });
    }
    debug_assert!(!issues.is_empty() || refs.declared_ref == refs.actual_ref);
    debug_assert!(!issues.is_empty() || (actual_bytes > 0 && actual_bytes <= profile.limits.max_frame_bytes));
    if issues.is_empty() {
        Ok(OuterFrameObservation {
            payload_ref: refs.actual_ref.to_string(),
            payload_bytes: actual_bytes,
        })
    } else {
        Err(issues)
    }
}

fn validate_limits(limits: &TransportLimits, issues: &mut impl VecSink<TransportIssue>) {
    for (field, value) in [
        ("max-listeners", limits.max_listeners),
        ("max-sessions", limits.max_sessions),
        ("max-streams-per-session", limits.max_streams_per_session),
        ("max-frame-bytes", limits.max_frame_bytes),
        ("max-datagram-bytes", limits.max_datagram_bytes),
        ("max-queued-events", limits.max_queued_events),
        ("max-queued-bytes", limits.max_queued_bytes),
        ("max-inflight-bytes", limits.max_inflight_bytes),
        ("operation-deadline-ticks", limits.operation_deadline_ticks),
    ] {
        validate_positive(field, value, issues);
    }
    if limits.max_frame_bytes > limits.max_queued_bytes || limits.max_frame_bytes > limits.max_inflight_bytes {
        issues.push_item(TransportIssue::FramingBoundExceedsProfile);
    }
}

fn validate_framing(profile: &TransportProfile, framing: &FramingProfile, issues: &mut impl VecSink<TransportIssue>) {
    validate_token(crate::shared::FieldTag("framing-profile-id"), &framing.profile_id, issues);
    validate_ref(crate::shared::FieldTag("framing-profile-ref"), &framing.profile_ref, issues);
    validate_positive("framing-max-frame-bytes", framing.max_frame_bytes, issues);
    validate_positive("length-prefix-bytes", framing.length_prefix_bytes, issues);
    if framing.max_frame_bytes > profile.limits.max_frame_bytes {
        issues.push_item(TransportIssue::FramingBoundExceedsProfile);
    }
}

pub(crate) fn validate_scoped_id(id: &ScopedTransportId, issues: &mut impl VecSink<TransportIssue>) {
    validate_ref(crate::shared::FieldTag("opaque-transport-id"), &id.opaque_ref, issues);
    validate_token(crate::shared::FieldTag("transport-id-service"), &id.service_id, issues);
    validate_positive("transport-id-generation", id.generation, issues);
}

pub(crate) fn validate_peer(peer: &PeerIdentityRefs, issues: &mut impl VecSink<TransportIssue>) {
    validate_ref(crate::shared::FieldTag("transport-identity-ref"), &peer.transport_identity_ref, issues);
    for (field, value) in [
        ("membership-ref", peer.membership_ref.as_deref()),
        ("application-principal-ref", peer.application_principal_ref.as_deref()),
        ("trust-decision-ref", peer.trust_decision_ref.as_deref()),
        ("capability-authority-ref", peer.capability_authority_ref.as_deref()),
        ("bootstrap-policy-ref", peer.bootstrap_policy_ref.as_deref()),
    ] {
        if let Some(value) = value {
            validate_ref(crate::shared::FieldTag(field), value, issues);
        }
    }
    if !peer.has_service_authority() {
        issues.push_item(TransportIssue::TransportIdentityWithoutServiceAuthority);
    }
}

pub(crate) fn validate_operation_id(value: &str, issues: &mut impl VecSink<TransportIssue>) {
    validate_ref(crate::shared::FieldTag("operation-id"), value, issues);
}

fn validate_token(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<TransportIssue>) {
    if value.is_empty() {
        issues.push_item(TransportIssue::EmptyField(field.0));
    } else if value.len() > MAX_TRANSPORT_TEXT_BYTES || !crate::fabric::valid_fabric_token(value) {
        issues.push_item(TransportIssue::MalformedField(field.0));
    }
}

fn validate_alpn(value: &str, issues: &mut impl VecSink<TransportIssue>) {
    if value.is_empty() {
        issues.push_item(TransportIssue::EmptyField("alpn"));
    } else if value.len() > MAX_TRANSPORT_TEXT_BYTES
        || !value.bytes().all(|byte| byte.is_ascii_graphic() && byte != b' ')
    {
        issues.push_item(TransportIssue::MalformedField("alpn"));
    }
}

fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<TransportIssue>) {
    if !crate::fabric::valid_blake3_ref(value) {
        issues.push_item(TransportIssue::MalformedContentRef(field.0));
    }
}

fn validate_positive(field: &'static str, value: u64, issues: &mut impl VecSink<TransportIssue>) {
    if value == 0 {
        issues.push_item(TransportIssue::ZeroLimit(field));
    }
}

fn validate_unique<T: Ord>(field: &'static str, values: &[T], issues: &mut impl VecSink<TransportIssue>) {
    let mut sorted = values.iter().collect::<Vec<_>>();
    sorted.sort();
    if sorted.windows(ADJACENT_PAIR_WIDTH).any(|pair| pair[0] == pair[1]) {
        issues.push_item(TransportIssue::DuplicateValue(field));
    }
    if values.len() > MAX_TRANSPORT_COLLECTION_ITEMS {
        issues.push_item(TransportIssue::CollectionLimitExceeded);
    }
}
