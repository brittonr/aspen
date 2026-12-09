//! Field-level checks shared by endpoint validation, export, and import.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_endpoint_identity(value: &str, issues: &mut impl VecSink<CrossProcessTransportIssue>) {
    let Some(identity) = value.strip_prefix(IROH_ENDPOINT_PREFIX) else {
        issues.push_item(CrossProcessTransportIssue::MalformedField("public-endpoint-identity"));
        return;
    };
    if identity.is_empty()
        || identity.len() > MAX_TRANSPORT_TEXT_BYTES
        || !identity.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        issues.push_item(CrossProcessTransportIssue::MalformedField("public-endpoint-identity"));
    }
}

pub(super) fn validate_resources(
    profile: &TransportProfile,
    descriptor: &CrossProcessEndpointDescriptor,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    for (field, value, maximum) in [
        ("max-sessions", descriptor.resources.max_sessions, profile.limits.max_sessions),
        ("max-frame-bytes", descriptor.resources.max_frame_bytes, profile.limits.max_frame_bytes),
        ("max-queued-bytes", descriptor.resources.max_queued_bytes, profile.limits.max_queued_bytes),
        ("max-inflight-bytes", descriptor.resources.max_inflight_bytes, profile.limits.max_inflight_bytes),
    ] {
        if value == 0 {
            issues.push_item(CrossProcessTransportIssue::InvalidResourceBound(field));
        } else if value > maximum {
            issues.push_item(CrossProcessTransportIssue::ResourceBoundExceeded(field));
        }
    }
    if descriptor.resources.max_frame_bytes > descriptor.resources.max_queued_bytes
        || descriptor.resources.max_frame_bytes > descriptor.resources.max_inflight_bytes
    {
        issues.push_item(CrossProcessTransportIssue::ResourceBoundExceeded("frame-accounting"));
    }
}

pub(super) fn validate_validity(
    validity: &EndpointValidityCohort,
    observed_tick: Option<u64>,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if validity.not_before_tick >= validity.expires_at_tick {
        issues.push_item(CrossProcessTransportIssue::InvalidValidityCohort);
        return;
    }
    if let Some(observed_tick) = observed_tick {
        if observed_tick < validity.not_before_tick {
            issues.push_item(CrossProcessTransportIssue::ValidityCohortNotStarted);
        }
        if observed_tick >= validity.expires_at_tick {
            issues.push_item(CrossProcessTransportIssue::ValidityCohortExpired);
        }
    }
}

pub(super) fn validate_disclosure(
    descriptor: &CrossProcessEndpointDescriptor,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if !descriptor.disclosure.default_readback_redacted {
        issues.push_item(CrossProcessTransportIssue::DefaultReadbackNotRedacted);
    }
    if descriptor.locators.is_empty() {
        issues.push_item(CrossProcessTransportIssue::MissingLocator);
    }
    if descriptor.locators.len() > MAX_ENDPOINT_LOCATORS {
        issues.push_item(CrossProcessTransportIssue::LocatorLimitExceeded);
    }
    let allowed = descriptor
        .disclosure
        .explicit_handoff_classes
        .iter()
        .copied()
        .collect::<alloc::collections::BTreeSet<_>>();
    if allowed.len() != descriptor.disclosure.explicit_handoff_classes.len() {
        issues.push_item(CrossProcessTransportIssue::DuplicateLocatorClass);
    }
    if allowed.contains(&EndpointLocatorClass::Custom) {
        issues.push_item(CrossProcessTransportIssue::UnsupportedLocatorClass);
    }
    if allowed.contains(&EndpointLocatorClass::Private) {
        issues.push_item(CrossProcessTransportIssue::PrivateLocatorDisclosure);
    }

    let mut observed = alloc::collections::BTreeSet::new();
    for locator in &descriptor.locators {
        validate_locator(locator, &allowed, issues);
        if !observed.insert(locator.clone()) {
            issues.push_item(CrossProcessTransportIssue::DuplicateLocator);
        }
    }
}

fn validate_locator(
    locator: &EndpointLocator,
    allowed: &alloc::collections::BTreeSet<EndpointLocatorClass>,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if locator.value.is_empty() || locator.value.len() > MAX_ENDPOINT_LOCATOR_BYTES {
        issues.push_item(CrossProcessTransportIssue::MalformedField("locator"));
    }
    let normalized = locator.value.to_ascii_lowercase();
    if FORBIDDEN_SECRET_MARKERS.iter().any(|marker| normalized.contains(marker)) {
        issues.push_item(CrossProcessTransportIssue::SecretBearingLocator);
    }
    if FORBIDDEN_HANDLE_MARKERS.iter().any(|marker| normalized.contains(marker)) {
        issues.push_item(CrossProcessTransportIssue::RawHandleLocator);
    }
    if locator.class == EndpointLocatorClass::Private {
        issues.push_item(CrossProcessTransportIssue::PrivateLocatorDisclosure);
    }
    if locator.class == EndpointLocatorClass::Custom {
        issues.push_item(CrossProcessTransportIssue::UnsupportedLocatorClass);
    }
    if !allowed.contains(&locator.class) {
        issues.push_item(CrossProcessTransportIssue::UndeclaredLocatorClass);
    }
    let has_class_prefix = match locator.class {
        EndpointLocatorClass::Ip => locator.value.starts_with(IP_LOCATOR_PREFIX),
        EndpointLocatorClass::Relay => locator.value.starts_with(RELAY_LOCATOR_PREFIX),
        EndpointLocatorClass::Custom => locator.value.starts_with(CUSTOM_LOCATOR_PREFIX),
        EndpointLocatorClass::Private => false,
    };
    if !has_class_prefix {
        issues.push_item(CrossProcessTransportIssue::LocatorClassMismatch);
    }
}

pub(super) fn validate_admission(
    admission: EndpointAdmissionState,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if !admission.registration_active {
        issues.push_item(CrossProcessTransportIssue::RegistrationRevoked);
    }
    if !admission.transport_capability_active {
        issues.push_item(CrossProcessTransportIssue::TransportCapabilityRevoked);
    }
    if !admission.protocol_capability_active {
        issues.push_item(CrossProcessTransportIssue::ProtocolCapabilityRevoked);
    }
    if !admission.profile_active {
        issues.push_item(CrossProcessTransportIssue::ProfileRevoked);
    }
    if !admission.listener_ready {
        issues.push_item(CrossProcessTransportIssue::ListenerNotReady);
    }
}

pub(super) fn validate_listener_binding(
    listener: &CrossProcessListenerState,
    descriptor: &CrossProcessEndpointDescriptor,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if listener.identity.listener_identity_ref != descriptor.listener_identity_ref
        || listener.identity.descriptor_ref != descriptor.descriptor_ref
    {
        issues.push_item(CrossProcessTransportIssue::ListenerIdentityMismatch);
    }
    if listener.identity.profile_id != descriptor.profile_id {
        issues.push_item(CrossProcessTransportIssue::ProfileIdentityMismatch);
    }
    if listener.identity.protocol_id != descriptor.protocol_id || listener.identity.alpn != descriptor.alpn {
        issues.push_item(CrossProcessTransportIssue::ProtocolIdentityMismatch);
    }
    if listener.identity.extension_id != descriptor.extension_id {
        issues.push_item(CrossProcessTransportIssue::ExtensionIdentityMismatch);
    }
    if listener.identity.service_id != descriptor.service_id {
        issues.push_item(CrossProcessTransportIssue::ServiceIdentityMismatch);
    }
    if listener.identity.generation != descriptor.generation {
        issues.push_item(CrossProcessTransportIssue::GenerationMismatch);
    }
}

pub(super) fn validate_expected_binding(
    descriptor: &CrossProcessEndpointDescriptor,
    expected: &ExpectedEndpointBinding,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if descriptor.profile_id != expected.profile_id || descriptor.profile_ref != expected.profile_ref {
        issues.push_item(CrossProcessTransportIssue::ProfileIdentityMismatch);
    }
    if descriptor.protocol_id != expected.protocol_id || descriptor.protocol_version != expected.protocol_version {
        issues.push_item(CrossProcessTransportIssue::ProtocolIdentityMismatch);
    }
    if descriptor.alpn != expected.alpn {
        issues.push_item(CrossProcessTransportIssue::AlpnMismatch);
    }
    if descriptor.extension_id != expected.extension_id {
        issues.push_item(CrossProcessTransportIssue::ExtensionIdentityMismatch);
    }
    if descriptor.service_id != expected.service_id {
        issues.push_item(CrossProcessTransportIssue::ServiceIdentityMismatch);
    }
    if descriptor.generation != expected.generation {
        issues.push_item(CrossProcessTransportIssue::GenerationMismatch);
    }
    if descriptor.public_endpoint_identity != expected.public_endpoint_identity {
        issues.push_item(CrossProcessTransportIssue::EndpointIdentityMismatch);
    }
    if descriptor.listener_identity_ref != expected.listener_identity_ref {
        issues.push_item(CrossProcessTransportIssue::ListenerIdentityMismatch);
    }
    if descriptor.expected_peer_context_ref != expected.peer_context_ref {
        issues.push_item(CrossProcessTransportIssue::PeerContextMismatch);
    }
}
