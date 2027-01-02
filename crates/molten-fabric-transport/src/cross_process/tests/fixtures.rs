use super::*;

pub(super) const PROFILE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const FRAMING_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const AUTHORITY_REF: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
pub(super) const LISTENER_REF: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
pub(super) const PEER_CONTEXT_REF: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
pub(super) const LOCATOR_COHORT_REF: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
pub(super) const VALIDITY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const LISTENER_CAPABILITY_REF: &str =
    "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const CLIENT_CAPABILITY_REF: &str =
    "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(super) const SESSION_REF: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(super) const REQUEST_REF: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
#[cfg(test)]
pub(super) const WRONG_REF: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
#[cfg(test)]
pub(super) const FAKE_ENDPOINT_ID: &str = "iroh:abcdefghijklmnopqrstuvwxyz234567";
#[cfg(test)]
pub(super) const FAKE_IP_LOCATOR: &str = "ip:127.0.0.1:49152";
pub(super) const PROFILE_LIMIT: u64 = 8;
pub(super) const FRAME_LIMIT: u64 = 4_096;
pub(super) const DATAGRAM_LIMIT: u64 = 1_024;
pub(super) const QUEUE_LIMIT: u64 = 16_384;
pub(super) const INFLIGHT_LIMIT: u64 = 8_192;
pub(super) const DEADLINE_WINDOW: u64 = 64;
pub(super) const LENGTH_PREFIX_BYTES: u64 = 8;
pub(super) const GENERATION: u64 = 1;
pub(super) const VALID_FROM_TICK: u64 = 1;
pub(super) const VALID_UNTIL_TICK: u64 = 100;
pub(super) const OBSERVED_TICK: u64 = 10;
pub const TEST_TIMEOUT_SECONDS: u64 = 10;
#[cfg(test)]
pub(super) const ACCEPT_TIMEOUT_MILLISECONDS: u64 = 25;
pub(super) const LISTENER_SECRET_BYTE: u8 = 7;
pub(super) const CLIENT_SECRET_BYTE: u8 = 9;
#[cfg(test)]
pub(super) const PAYLOAD: &[u8] = b"bounded-cross-process-iroh-frame";
#[cfg(test)]
pub(super) const OUTER_BINDING_INDEX: usize = 2;
#[cfg(test)]
pub(super) const OUTER_CHECKS_INDEX: usize = 3;
#[cfg(test)]
pub(super) const OUTER_FIELD_COUNT: usize = 4;

pub(super) fn test_profile() -> Profile {
    crate::canonical::records::fixture_profile(TransportProfile {
        schema: TRANSPORT_PROFILE_SCHEMA.to_string(),
        profile_id: "iroh-cross-process-v1".to_string(),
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

pub(super) fn protocol() -> ProtocolDescriptor {
    ProtocolDescriptor {
        schema: TRANSPORT_PROTOCOL_SCHEMA.to_string(),
        protocol_id: "cross-process-echo".to_string(),
        version: "v1".to_string(),
        alpn: "molten/cross-process-echo/1".to_string(),
        extension_id: "cross-process-extension".to_string(),
        service_id: "cross-process-service".to_string(),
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

pub(super) fn validity() -> EndpointValidityCohort {
    EndpointValidityCohort {
        cohort_ref: VALIDITY_REF.to_string(),
        not_before_tick: VALID_FROM_TICK,
        expires_at_tick: VALID_UNTIL_TICK,
    }
}

pub(super) fn disclosure() -> EndpointDisclosurePolicy {
    EndpointDisclosurePolicy {
        explicit_handoff_classes: vec![EndpointLocatorClass::Ip],
        default_readback_redacted: true,
    }
}

#[cfg(test)]
pub(super) fn fake_bindings() -> EndpointDescriptorBindings {
    EndpointDescriptorBindings {
        public_endpoint_identity: FAKE_ENDPOINT_ID.to_string(),
        listener_identity_ref: LISTENER_REF.to_string(),
        expected_peer_context_ref: PEER_CONTEXT_REF.to_string(),
        locator_cohort_ref: LOCATOR_COHORT_REF.to_string(),
        locators: vec![EndpointLocator {
            class: EndpointLocatorClass::Ip,
            value: FAKE_IP_LOCATOR.to_string(),
        }],
        disclosure: disclosure(),
        resources: EndpointResourceBounds {
            max_sessions: PROFILE_LIMIT,
            max_frame_bytes: FRAME_LIMIT,
            max_queued_bytes: QUEUE_LIMIT,
            max_inflight_bytes: INFLIGHT_LIMIT,
        },
        validity: validity(),
    }
}

pub(super) fn capability(byte: u8, capability_ref: &str) -> EndpointCapability {
    EndpointCapability::from_fixture_secret_bytes([byte; IROH_SECRET_KEY_BYTES], capability_ref)
}

pub(super) fn bind_addr() -> std::net::SocketAddr {
    std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0))
}

pub(super) fn expected(endpoint: &Endpoint) -> ExpectedEndpointBinding {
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

#[cfg(test)]
pub(super) fn effect_binding(profile: &Profile) -> molten_transport_fabric::fabric::CanonicalPortBinding {
    let descriptor = channel_port_descriptor(profile);
    molten_transport_fabric::fabric::resolve_canonical_port_binding(
        std::slice::from_ref(&descriptor),
        &molten_transport_fabric::fabric::FabricPortRequirement {
            port_id: descriptor.port_id.clone(),
            version: descriptor.version.clone(),
            class: descriptor.class,
            operation_classes: descriptor.operation_classes.clone(),
            input_schema_refs: descriptor.input_schema_refs.clone(),
            output_schema_refs: descriptor.output_schema_refs.clone(),
            allowed_authorities: descriptor.authority_requirements.clone(),
            available_resources: descriptor.resource_requirements.clone(),
            expected_determinism: descriptor.determinism,
            expected_replay: descriptor.replay,
            expected_profile: descriptor.implementation_profile.clone(),
        },
    )
    .expect("cross-process transport binding")
}

#[cfg(test)]
pub(super) struct EffectCall<'a> {
    pub(super) operation: &'a str,
    pub(super) request_ref: &'a str,
    pub(super) accounted_bytes: u64,
}

#[cfg(test)]
pub(super) fn effect_request(
    binding: &molten_transport_fabric::fabric::CanonicalPortBinding,
    call: EffectCall<'_>,
) -> molten_core::system_extension::TypedEffectRequest {
    molten_core::system_extension::TypedEffectRequest {
        target: molten_core::system_extension::EffectTarget::FabricPort(binding.binding.key.clone()),
        operation: call.operation.to_string(),
        input_schema_ref: TRANSPORT_COMMAND_SCHEMA.to_string(),
        output_schema_ref: TRANSPORT_EVENT_SCHEMA.to_string(),
        request_ref: call.request_ref.to_string(),
        generation: molten_core::system_extension::Generation::new(GENERATION),
        incarnation: molten_core::system_extension::Incarnation::new(0),
        accounted_bytes: call.accounted_bytes,
    }
}

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[cfg(test)]
#[test]
pub(super) fn canonical_endpoint_roundtrips_and_default_status_redacts_raw_locators() {
    let fixture = test_profile();
    assert_eq!(fixture, crate::profile(&fixture.profile).expect("canonical fixture profile"));
    let endpoint = endpoint(&fixture.profile, &protocol(), &fake_bindings()).expect("canonical endpoint");
    let parsed = parse_endpoint(&endpoint.value).expect("parsed endpoint");
    assert_eq!(parsed, endpoint);
    let handoff_text = molten_preserves_shell::to_text(&endpoint.value).expect("handoff text");
    assert!(handoff_text.contains(FAKE_IP_LOCATOR));

    let status = endpoint_status(&endpoint.descriptor).expect("endpoint status");
    let status_text = molten_preserves_shell::to_text(&status.value).expect("status text");
    assert!(status_text.contains("locator-classes"));
    assert!(!status_text.contains(FAKE_IP_LOCATOR));
    assert!(!status_text.contains("private-key"));
    assert!(!status_text.contains("iroh::Endpoint"));
}

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[cfg(test)]
#[test]
pub(super) fn canonical_endpoint_import_rejects_a_tampered_binding_reference() {
    let endpoint = endpoint(&test_profile().profile, &protocol(), &fake_bindings()).expect("canonical endpoint");
    let fields = endpoint
        .value
        .collect_simple_record("fabric-transport-endpoint-descriptor-v1", Some(OUTER_FIELD_COUNT))
        .expect("endpoint outer record");
    let values = fields.iter().collect::<Vec<_>>();
    let tampered = molten_preserves_shell::record("fabric-transport-endpoint-descriptor-v1", vec![
        molten_preserves_shell::string(CROSS_PROCESS_ENDPOINT_HANDOFF_SCHEMA),
        molten_preserves_shell::string(WRONG_REF),
        molten_preserves_shell::value_to_iovalue(&values[OUTER_BINDING_INDEX]),
        molten_preserves_shell::value_to_iovalue(&values[OUTER_CHECKS_INDEX]),
    ]);
    let error = parse_endpoint(&tampered).expect_err("tampered ref must deny");
    assert!(error.to_string().contains("descriptor ref mismatch"));
}
