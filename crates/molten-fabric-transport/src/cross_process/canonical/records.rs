use super::*;

pub const CROSS_PROCESS_ENDPOINT_HANDOFF_SCHEMA: &str = "molten.fabric.transport.endpoint-handoff.v1";
pub const CROSS_PROCESS_ENDPOINT_STATUS_SCHEMA: &str = "molten.fabric.transport.endpoint-status.v1";

pub(super) const ENDPOINT_BINDING_RECORD: &str = "fabric-transport-endpoint-binding-v1";
pub(super) const ENDPOINT_DESCRIPTOR_RECORD: &str = "fabric-transport-endpoint-descriptor-v1";
pub(super) const ENDPOINT_STATUS_RECORD: &str = "fabric-transport-endpoint-status-v1";
pub(super) const LOCATOR_RECORD: &str = "locator";
pub(super) const RESOURCES_RECORD: &str = "resources";
pub(super) const VALIDITY_RECORD: &str = "validity";
pub(super) const CHECKS_RECORD: &str = "checks";
pub(super) const ENDPOINT_BINDING_FIELD_COUNT: usize = 21;
pub(super) const ENDPOINT_DESCRIPTOR_FIELD_COUNT: usize = 4;
pub(super) const LOCATOR_FIELD_COUNT: usize = 2;
pub(super) const RESOURCE_FIELD_COUNT: usize = 4;
pub(super) const RESOURCE_QUEUED_INDEX: usize = 2;
pub(super) const RESOURCE_INFLIGHT_INDEX: usize = 3;
pub(super) const VALIDITY_FIELD_COUNT: usize = 3;
pub(super) const VALIDITY_EXPIRY_INDEX: usize = 2;
pub(super) const MAX_CANONICAL_LOCATORS: usize = MAX_ENDPOINT_LOCATORS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointDescriptorBindings {
    pub public_endpoint_identity: String,
    pub listener_identity_ref: String,
    pub expected_peer_context_ref: String,
    pub locator_cohort_ref: String,
    pub locators: Vec<EndpointLocator>,
    pub disclosure: EndpointDisclosurePolicy,
    pub resources: EndpointResourceBounds,
    pub validity: EndpointValidityCohort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub descriptor: CrossProcessEndpointDescriptor,
    pub descriptor_ref: String,
    pub handoff_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointStatus {
    pub status: EndpointStatusReadback,
    pub status_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn endpoint(
    profile: &TransportProfile,
    protocol: &ProtocolDescriptor,
    bindings: &EndpointDescriptorBindings,
) -> molten_node_host::error::Result<Endpoint> {
    let binding_value = endpoint_binding_value(profile, protocol, bindings);
    let descriptor_ref = molten_preserves_shell::canonical_hash(&binding_value)?;
    let descriptor = CrossProcessEndpointDescriptor {
        schema: CROSS_PROCESS_ENDPOINT_SCHEMA.to_string(),
        descriptor_ref: descriptor_ref.clone(),
        profile_id: profile.profile_id.clone(),
        profile_ref: profile.profile_ref.clone(),
        protocol_id: protocol.protocol_id.clone(),
        protocol_version: protocol.version.clone(),
        alpn: protocol.alpn.clone(),
        extension_id: protocol.extension_id.clone(),
        service_id: protocol.service_id.clone(),
        generation: protocol.generation,
        public_endpoint_identity: bindings.public_endpoint_identity.clone(),
        listener_identity_ref: bindings.listener_identity_ref.clone(),
        expected_peer_context_ref: bindings.expected_peer_context_ref.clone(),
        locator_cohort_ref: bindings.locator_cohort_ref.clone(),
        locators: bindings.locators.clone(),
        disclosure: bindings.disclosure.clone(),
        framing_profile_ref: protocol.framing.profile_ref.clone(),
        resources: bindings.resources.clone(),
        validity: bindings.validity.clone(),
        non_claims: profile.non_claims.clone(),
    };
    validate_cross_process_endpoint(profile, protocol, &descriptor)
        .map_err(|issues| validation_error("canonical endpoint descriptor", &issues))?;
    let value = endpoint_descriptor_value(&descriptor_ref, binding_value);
    let handoff_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(descriptor.descriptor_ref, descriptor_ref);
    debug_assert!(!handoff_ref.is_empty());
    Ok(Endpoint {
        descriptor,
        descriptor_ref,
        handoff_ref,
        value,
    })
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn parse_endpoint(value: &preserves::IOValue) -> molten_node_host::error::Result<Endpoint> {
    let outer = simple_record(value, ENDPOINT_DESCRIPTOR_RECORD, ENDPOINT_DESCRIPTOR_FIELD_COUNT)?;
    let mut outer = outer.as_slice().iter();
    let schema = required_string(next_field(&mut outer, "endpoint handoff schema")?, "endpoint handoff schema")?;
    if schema != CROSS_PROCESS_ENDPOINT_HANDOFF_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process endpoint handoff schema mismatch",
        ));
    }
    let declared_descriptor_ref =
        required_ref(next_field(&mut outer, "endpoint descriptor ref")?, "endpoint descriptor ref")?;
    let binding_value = molten_preserves_shell::value_to_iovalue(next_field(&mut outer, "endpoint binding")?);
    let actual_descriptor_ref = molten_preserves_shell::canonical_hash(&binding_value)?;
    if declared_descriptor_ref != actual_descriptor_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process endpoint descriptor ref mismatch",
        ));
    }
    let descriptor = parse_endpoint_binding(&binding_value, &declared_descriptor_ref)?;
    let handoff_ref = molten_preserves_shell::canonical_hash(value)?;
    debug_assert_eq!(descriptor.descriptor_ref, declared_descriptor_ref);
    debug_assert!(!handoff_ref.is_empty());
    Ok(Endpoint {
        descriptor,
        descriptor_ref: declared_descriptor_ref,
        handoff_ref,
        value: value.clone(),
    })
}

// r[impl molten.fabric_transport.cross_process_endpoint]
pub fn endpoint_status(descriptor: &CrossProcessEndpointDescriptor) -> molten_node_host::error::Result<EndpointStatus> {
    let status = endpoint_status_readback(descriptor);
    let value = molten_preserves_shell::record(ENDPOINT_STATUS_RECORD, vec![
        molten_preserves_shell::string(CROSS_PROCESS_ENDPOINT_STATUS_SCHEMA),
        field("descriptor-ref", molten_preserves_shell::string(&status.descriptor_ref)),
        field("public-endpoint-identity", molten_preserves_shell::string(&status.public_endpoint_identity)),
        field("profile-id", molten_preserves_shell::string(&status.profile_id)),
        field("protocol-id", molten_preserves_shell::string(&status.protocol_id)),
        field("service-id", molten_preserves_shell::string(&status.service_id)),
        field("generation", molten_preserves_shell::u64_value(status.generation)),
        field("locator-cohort-ref", molten_preserves_shell::string(&status.locator_cohort_ref)),
        field("locator-classes", strings_value(status.locator_classes.iter().map(|class| class.as_str()))),
        field("validity-cohort-ref", molten_preserves_shell::string(&status.validity_cohort_ref)),
        field("non-claims", strings_value(status.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "raw-locators-redacted",
            "secrets-excluded",
            "runtime-handles-excluded",
            "connectivity-is-not-authority",
        ]),
    ]);
    let status_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(status.descriptor_ref, descriptor.descriptor_ref);
    debug_assert!(!status_ref.is_empty());
    Ok(EndpointStatus {
        status,
        status_ref,
        value,
    })
}

pub(super) fn endpoint_binding_value(
    profile: &TransportProfile,
    protocol: &ProtocolDescriptor,
    bindings: &EndpointDescriptorBindings,
) -> preserves::IOValue {
    molten_preserves_shell::record(ENDPOINT_BINDING_RECORD, vec![
        molten_preserves_shell::string(CROSS_PROCESS_ENDPOINT_SCHEMA),
        molten_preserves_shell::string(&profile.profile_id),
        molten_preserves_shell::string(&profile.profile_ref),
        molten_preserves_shell::string(&protocol.protocol_id),
        molten_preserves_shell::string(&protocol.version),
        molten_preserves_shell::string(&protocol.alpn),
        molten_preserves_shell::string(&protocol.extension_id),
        molten_preserves_shell::string(&protocol.service_id),
        molten_preserves_shell::u64_value(protocol.generation),
        molten_preserves_shell::string(&bindings.public_endpoint_identity),
        molten_preserves_shell::string(&bindings.listener_identity_ref),
        molten_preserves_shell::string(&bindings.expected_peer_context_ref),
        molten_preserves_shell::string(&bindings.locator_cohort_ref),
        molten_preserves_shell::sequence(
            bindings
                .locators
                .iter()
                .map(|locator| {
                    molten_preserves_shell::record(LOCATOR_RECORD, vec![
                        molten_preserves_shell::string(locator.class.as_str()),
                        molten_preserves_shell::string(&locator.value),
                    ])
                })
                .collect(),
        ),
        strings_value(bindings.disclosure.explicit_handoff_classes.iter().map(|class| class.as_str())),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
            bindings.disclosure.default_readback_redacted,
        )),
        molten_preserves_shell::string(&protocol.framing.profile_ref),
        molten_preserves_shell::record(RESOURCES_RECORD, vec![
            molten_preserves_shell::u64_value(bindings.resources.max_sessions),
            molten_preserves_shell::u64_value(bindings.resources.max_frame_bytes),
            molten_preserves_shell::u64_value(bindings.resources.max_queued_bytes),
            molten_preserves_shell::u64_value(bindings.resources.max_inflight_bytes),
        ]),
        molten_preserves_shell::record(VALIDITY_RECORD, vec![
            molten_preserves_shell::string(&bindings.validity.cohort_ref),
            molten_preserves_shell::u64_value(bindings.validity.not_before_tick),
            molten_preserves_shell::u64_value(bindings.validity.expires_at_tick),
        ]),
        strings_value(profile.non_claims.iter().map(|claim| claim.as_str())),
        checks(&[
            "exact-profile-and-protocol-bound",
            "locator-disclosure-explicit",
            "validity-and-resource-cohorts-bound",
            "secrets-and-runtime-handles-excluded",
        ]),
    ])
}

pub(super) fn endpoint_descriptor_value(descriptor_ref: &str, binding_value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(ENDPOINT_DESCRIPTOR_RECORD, vec![
        molten_preserves_shell::string(CROSS_PROCESS_ENDPOINT_HANDOFF_SCHEMA),
        molten_preserves_shell::string(descriptor_ref),
        binding_value,
        checks(&[
            "binding-ref-recomputed-on-import",
            "explicit-handoff-only",
            "possession-is-not-authority",
        ]),
    ])
}

pub(super) fn parse_endpoint_binding(
    value: &preserves::IOValue,
    descriptor_ref: &str,
) -> molten_node_host::error::Result<CrossProcessEndpointDescriptor> {
    let fields = simple_record(value, ENDPOINT_BINDING_RECORD, ENDPOINT_BINDING_FIELD_COUNT)?;
    let mut fields = fields.as_slice().iter();
    let schema = required_string(next_field(&mut fields, "endpoint schema")?, "endpoint schema")?;
    let profile_id = required_string(next_field(&mut fields, "profile id")?, "profile id")?;
    let profile_ref = required_ref(next_field(&mut fields, "profile ref")?, "profile ref")?;
    let protocol_id = required_string(next_field(&mut fields, "protocol id")?, "protocol id")?;
    let protocol_version = required_string(next_field(&mut fields, "protocol version")?, "protocol version")?;
    let alpn = required_string(next_field(&mut fields, "ALPN")?, "ALPN")?;
    let extension_id = required_string(next_field(&mut fields, "extension id")?, "extension id")?;
    let service_id = required_string(next_field(&mut fields, "service id")?, "service id")?;
    let generation = required_u64(next_field(&mut fields, "generation")?, "generation")?;
    let public_endpoint_identity =
        required_string(next_field(&mut fields, "public endpoint identity")?, "public endpoint identity")?;
    let listener_identity_ref =
        required_ref(next_field(&mut fields, "listener identity ref")?, "listener identity ref")?;
    let expected_peer_context_ref = required_ref(next_field(&mut fields, "peer context ref")?, "peer context ref")?;
    let locator_cohort_ref = required_ref(next_field(&mut fields, "locator cohort ref")?, "locator cohort ref")?;
    let locators = parse_locators(next_field(&mut fields, "locators")?)?;
    let explicit_handoff_classes = parse_locator_classes(next_field(&mut fields, "disclosure classes")?)?;
    let is_default_readback_redacted =
        required_bool(next_field(&mut fields, "default redaction")?, "default redaction")?;
    let framing_profile_ref = required_ref(next_field(&mut fields, "framing ref")?, "framing ref")?;
    let resources = parse_resources(next_field(&mut fields, "resources")?)?;
    let validity = parse_validity(next_field(&mut fields, "validity")?)?;
    let non_claims = parse_non_claims(next_field(&mut fields, "non-claims")?)?;
    let _checks = next_field(&mut fields, "checks")?;
    debug_assert!(fields.next().is_none());
    debug_assert!(!descriptor_ref.is_empty());
    Ok(CrossProcessEndpointDescriptor {
        schema,
        descriptor_ref: descriptor_ref.to_string(),
        profile_id,
        profile_ref,
        protocol_id,
        protocol_version,
        alpn,
        extension_id,
        service_id,
        generation,
        public_endpoint_identity,
        listener_identity_ref,
        expected_peer_context_ref,
        locator_cohort_ref,
        locators,
        disclosure: EndpointDisclosurePolicy {
            explicit_handoff_classes,
            default_readback_redacted: is_default_readback_redacted,
        },
        framing_profile_ref,
        resources,
        validity,
        non_claims,
    })
}
