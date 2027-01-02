//! Endpoint descriptor validation, export planning, import admission, and readback.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Everything `plan_endpoint_export` checks before a listener publishes its descriptor.
#[derive(Debug, Clone, Copy)]
pub struct EndpointExportInput<'a> {
    pub profile: &'a TransportProfile,
    pub protocol: &'a ProtocolDescriptor,
    pub descriptor: &'a CrossProcessEndpointDescriptor,
    pub listener: &'a CrossProcessListenerState,
    pub admission: EndpointAdmissionState,
    pub observed_tick: u64,
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn validate_cross_process_endpoint(
    profile: &TransportProfile,
    protocol: &ProtocolDescriptor,
    descriptor: &CrossProcessEndpointDescriptor,
) -> Result<(), Vec<CrossProcessTransportIssue>> {
    let mut issues = Vec::new();
    if validate_transport_profile(profile).is_err() {
        issues.push(CrossProcessTransportIssue::InvalidTransportProfile);
    }
    if validate_protocol_descriptor(profile, protocol).is_err() {
        issues.push(CrossProcessTransportIssue::InvalidProtocolDescriptor);
    }
    if profile.adapter_kind != TransportAdapterKind::IrohLive {
        issues.push(CrossProcessTransportIssue::ProfileAdapterMismatch);
    }
    if descriptor.schema != CROSS_PROCESS_ENDPOINT_SCHEMA {
        issues.push(CrossProcessTransportIssue::EndpointSchemaMismatch);
    }
    validate_ref(crate::shared::FieldTag("descriptor-ref"), &descriptor.descriptor_ref, &mut issues);
    validate_token(crate::shared::FieldTag("endpoint-profile-id"), &descriptor.profile_id, &mut issues);
    validate_ref(crate::shared::FieldTag("endpoint-profile-ref"), &descriptor.profile_ref, &mut issues);
    validate_token(crate::shared::FieldTag("endpoint-protocol-id"), &descriptor.protocol_id, &mut issues);
    validate_token(crate::shared::FieldTag("endpoint-protocol-version"), &descriptor.protocol_version, &mut issues);
    validate_alpn(&descriptor.alpn, &mut issues);
    validate_token(crate::shared::FieldTag("endpoint-extension-id"), &descriptor.extension_id, &mut issues);
    validate_token(crate::shared::FieldTag("endpoint-service-id"), &descriptor.service_id, &mut issues);
    validate_ref(crate::shared::FieldTag("listener-identity-ref"), &descriptor.listener_identity_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("peer-context-ref"), &descriptor.expected_peer_context_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("locator-cohort-ref"), &descriptor.locator_cohort_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("framing-profile-ref"), &descriptor.framing_profile_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("validity-cohort-ref"), &descriptor.validity.cohort_ref, &mut issues);
    checks::validate_endpoint_identity(&descriptor.public_endpoint_identity, &mut issues);

    if descriptor.profile_id != profile.profile_id || descriptor.profile_ref != profile.profile_ref {
        issues.push(CrossProcessTransportIssue::ProfileIdentityMismatch);
    }
    if descriptor.protocol_id != protocol.protocol_id || descriptor.protocol_version != protocol.version {
        issues.push(CrossProcessTransportIssue::ProtocolIdentityMismatch);
    }
    if descriptor.alpn != protocol.alpn {
        issues.push(CrossProcessTransportIssue::AlpnMismatch);
    }
    if descriptor.extension_id != protocol.extension_id {
        issues.push(CrossProcessTransportIssue::ExtensionIdentityMismatch);
    }
    if descriptor.service_id != protocol.service_id {
        issues.push(CrossProcessTransportIssue::ServiceIdentityMismatch);
    }
    if descriptor.generation != protocol.generation {
        issues.push(CrossProcessTransportIssue::GenerationMismatch);
    }
    if descriptor.framing_profile_ref != protocol.framing.profile_ref
        || descriptor.resources.max_frame_bytes != protocol.framing.max_frame_bytes
    {
        issues.push(CrossProcessTransportIssue::FramingProfileMismatch);
    }

    checks::validate_resources(profile, descriptor, &mut issues);
    checks::validate_validity(&descriptor.validity, None, &mut issues);
    checks::validate_disclosure(descriptor, &mut issues);
    issues.extend(
        REQUIRED_TRANSPORT_NON_CLAIMS
            .into_iter()
            .filter(|required| !descriptor.non_claims.contains(required))
            .map(CrossProcessTransportIssue::MissingNonClaim),
    );
    debug_assert!(!issues.is_empty() || descriptor.schema == CROSS_PROCESS_ENDPOINT_SCHEMA);
    debug_assert!(!issues.is_empty() || profile.adapter_kind == TransportAdapterKind::IrohLive);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn plan_endpoint_export(
    input: EndpointExportInput<'_>,
) -> Result<EndpointExportPlan, Vec<CrossProcessTransportIssue>> {
    let EndpointExportInput {
        profile,
        protocol,
        descriptor,
        listener,
        admission,
        observed_tick,
    } = input;
    let mut issues = validate_cross_process_endpoint(profile, protocol, descriptor).err().unwrap_or_default();
    checks::validate_admission(admission, &mut issues);
    if !listener.is_ready() {
        issues.push(CrossProcessTransportIssue::ListenerNotReady);
    }
    checks::validate_listener_binding(listener, descriptor, &mut issues);
    checks::validate_validity(&descriptor.validity, Some(observed_tick), &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(listener.is_ready());
    debug_assert!(issues.is_empty());
    Ok(EndpointExportPlan {
        descriptor: descriptor.clone(),
        status: endpoint_status_readback(descriptor),
    })
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn admit_endpoint_import(
    profile: &TransportProfile,
    protocol: &ProtocolDescriptor,
    descriptor: &CrossProcessEndpointDescriptor,
    expected: &ExpectedEndpointBinding,
    admission: EndpointAdmissionState,
) -> Result<EndpointDialPlan, Vec<CrossProcessTransportIssue>> {
    let mut issues = validate_cross_process_endpoint(profile, protocol, descriptor).err().unwrap_or_default();
    checks::validate_admission(admission, &mut issues);
    checks::validate_expected_binding(descriptor, expected, &mut issues);
    checks::validate_validity(&descriptor.validity, Some(expected.observed_tick), &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(descriptor.alpn, expected.alpn);
    debug_assert!(issues.is_empty());
    Ok(EndpointDialPlan {
        descriptor_ref: descriptor.descriptor_ref.clone(),
        public_endpoint_identity: descriptor.public_endpoint_identity.clone(),
        locators: descriptor.locators.clone(),
        profile_id: descriptor.profile_id.clone(),
        protocol_id: descriptor.protocol_id.clone(),
        alpn: descriptor.alpn.clone(),
        service_id: descriptor.service_id.clone(),
        generation: descriptor.generation,
        peer_context_ref: descriptor.expected_peer_context_ref.clone(),
        resources: descriptor.resources.clone(),
    })
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn endpoint_status_readback(descriptor: &CrossProcessEndpointDescriptor) -> EndpointStatusReadback {
    let mut locator_classes = descriptor.locators.iter().map(|locator| locator.class).collect::<Vec<_>>();
    locator_classes.sort();
    locator_classes.dedup();
    EndpointStatusReadback {
        descriptor_ref: descriptor.descriptor_ref.clone(),
        public_endpoint_identity: descriptor.public_endpoint_identity.clone(),
        profile_id: descriptor.profile_id.clone(),
        protocol_id: descriptor.protocol_id.clone(),
        service_id: descriptor.service_id.clone(),
        generation: descriptor.generation,
        locator_cohort_ref: descriptor.locator_cohort_ref.clone(),
        locator_classes,
        validity_cohort_ref: descriptor.validity.cohort_ref.clone(),
        non_claims: descriptor.non_claims.clone(),
    }
}
