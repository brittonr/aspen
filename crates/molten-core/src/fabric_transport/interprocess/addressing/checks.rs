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
    let allowed = validate_disclosure_classes(&descriptor.disclosure.explicit_handoff_classes, issues);
    let mut observed = alloc::collections::BTreeSet::new();
    for locator in &descriptor.locators {
        validate_locator(locator, &allowed, issues);
        if !observed.insert(locator.clone()) {
            issues.push_item(CrossProcessTransportIssue::DuplicateLocator);
        }
    }
}

fn validate_disclosure_classes(
    classes: &[EndpointLocatorClass],
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) -> alloc::collections::BTreeSet<EndpointLocatorClass> {
    let allowed = classes.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    if allowed.len() != classes.len() {
        issues.push_item(CrossProcessTransportIssue::DuplicateLocatorClass);
    }
    if allowed.contains(&EndpointLocatorClass::Custom) {
        issues.push_item(CrossProcessTransportIssue::UnsupportedLocatorClass);
    }
    if allowed.contains(&EndpointLocatorClass::Private) {
        issues.push_item(CrossProcessTransportIssue::PrivateLocatorDisclosure);
    }
    allowed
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
    validate_locator_class(locator, allowed, issues);
}

fn validate_locator_class(
    locator: &EndpointLocator,
    allowed: &alloc::collections::BTreeSet<EndpointLocatorClass>,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    if locator.class == EndpointLocatorClass::Private {
        issues.push_item(CrossProcessTransportIssue::PrivateLocatorDisclosure);
    }
    if locator.class == EndpointLocatorClass::Custom {
        issues.push_item(CrossProcessTransportIssue::UnsupportedLocatorClass);
    }
    if !allowed.contains(&locator.class) {
        issues.push_item(CrossProcessTransportIssue::UndeclaredLocatorClass);
    }
    if !has_locator_prefix(locator) {
        issues.push_item(CrossProcessTransportIssue::LocatorClassMismatch);
    }
}

fn has_locator_prefix(locator: &EndpointLocator) -> bool {
    match locator.class {
        EndpointLocatorClass::Ip => locator.value.starts_with(IP_LOCATOR_PREFIX),
        EndpointLocatorClass::Relay => locator.value.starts_with(RELAY_LOCATOR_PREFIX),
        EndpointLocatorClass::Custom => locator.value.starts_with(CUSTOM_LOCATOR_PREFIX),
        EndpointLocatorClass::Private => false,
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
    let id = &listener.identity;
    let is_id_mismatch =
        id.listener_identity_ref != descriptor.listener_identity_ref || id.descriptor_ref != descriptor.descriptor_ref;
    let is_proto_mismatch = id.protocol_id != descriptor.protocol_id || id.alpn != descriptor.alpn;
    for (mismatch, issue) in [
        (is_id_mismatch, CrossProcessTransportIssue::ListenerIdentityMismatch),
        (id.profile_id != descriptor.profile_id, CrossProcessTransportIssue::ProfileIdentityMismatch),
        (is_proto_mismatch, CrossProcessTransportIssue::ProtocolIdentityMismatch),
        (id.extension_id != descriptor.extension_id, CrossProcessTransportIssue::ExtensionIdentityMismatch),
        (id.service_id != descriptor.service_id, CrossProcessTransportIssue::ServiceIdentityMismatch),
        (id.generation != descriptor.generation, CrossProcessTransportIssue::GenerationMismatch),
    ] {
        if mismatch {
            issues.push_item(issue);
        }
    }
}

pub(super) fn validate_expected_binding(
    descriptor: &CrossProcessEndpointDescriptor,
    expected: &ExpectedEndpointBinding,
    issues: &mut impl VecSink<CrossProcessTransportIssue>,
) {
    for (mismatch, issue) in [
        (
            descriptor.profile_id != expected.profile_id || descriptor.profile_ref != expected.profile_ref,
            CrossProcessTransportIssue::ProfileIdentityMismatch,
        ),
        (
            descriptor.protocol_id != expected.protocol_id || descriptor.protocol_version != expected.protocol_version,
            CrossProcessTransportIssue::ProtocolIdentityMismatch,
        ),
        (descriptor.alpn != expected.alpn, CrossProcessTransportIssue::AlpnMismatch),
        (
            descriptor.extension_id != expected.extension_id,
            CrossProcessTransportIssue::ExtensionIdentityMismatch,
        ),
        (descriptor.service_id != expected.service_id, CrossProcessTransportIssue::ServiceIdentityMismatch),
        (descriptor.generation != expected.generation, CrossProcessTransportIssue::GenerationMismatch),
        (
            descriptor.public_endpoint_identity != expected.public_endpoint_identity,
            CrossProcessTransportIssue::EndpointIdentityMismatch,
        ),
        (
            descriptor.listener_identity_ref != expected.listener_identity_ref,
            CrossProcessTransportIssue::ListenerIdentityMismatch,
        ),
        (
            descriptor.expected_peer_context_ref != expected.peer_context_ref,
            CrossProcessTransportIssue::PeerContextMismatch,
        ),
    ] {
        if mismatch {
            issues.push_item(issue);
        }
    }
}
