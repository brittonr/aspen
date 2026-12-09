use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod addressing;
mod attestation;
mod lifecycle;

const PROFILE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FRAMING_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const AUTHORITY_REF: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const DESCRIPTOR_REF: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const LISTENER_REF: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const PEER_CONTEXT_REF: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const LOCATOR_COHORT_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const VALIDITY_COHORT_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const SESSION_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const CLEANUP_REF: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const ENDPOINT_IDENTITY: &str = "iroh:abcdefghijklmnopqrstuvwxyz234567";
const IP_LOCATOR: &str = "ip:127.0.0.1:49152";
const RELAY_LOCATOR: &str = "relay:https://relay.example.invalid";
const GENERATION: u64 = 1;
const REPLACEMENT_GENERATION: u64 = GENERATION + 1;
const STALE_GENERATION: u64 = REPLACEMENT_GENERATION;
const LISTENER_LIMIT: u64 = 2;
const SESSION_LIMIT: u64 = 2;
const STREAM_LIMIT: u64 = 4;
const FRAME_LIMIT: u64 = 1_024;
const DATAGRAM_LIMIT: u64 = 512;
const QUEUE_EVENT_LIMIT: u64 = 8;
const QUEUE_BYTE_LIMIT: u64 = 4_096;
const INFLIGHT_LIMIT: u64 = 2_048;
const DEADLINE_WINDOW: u64 = 32;
const LENGTH_PREFIX_BYTES: u64 = 4;
const VALID_FROM_TICK: u64 = 10;
const VALID_UNTIL_TICK: u64 = 100;
const OBSERVED_TICK: u64 = 20;
const FRAME_BYTES: u64 = 64;
const OVERSIZED_FRAME_BYTES: u64 = FRAME_LIMIT + 1;

fn profile() -> TransportProfile {
    TransportProfile {
        schema: TRANSPORT_PROFILE_SCHEMA.to_string(),
        profile_id: "iroh-cross-process-v1".to_string(),
        profile_ref: PROFILE_REF.to_string(),
        adapter_kind: TransportAdapterKind::IrohLive,
        capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
        ],
        limits: TransportLimits {
            max_listeners: LISTENER_LIMIT,
            max_sessions: SESSION_LIMIT,
            max_streams_per_session: STREAM_LIMIT,
            max_frame_bytes: FRAME_LIMIT,
            max_datagram_bytes: DATAGRAM_LIMIT,
            max_queued_events: QUEUE_EVENT_LIMIT,
            max_queued_bytes: QUEUE_BYTE_LIMIT,
            max_inflight_bytes: INFLIGHT_LIMIT,
            operation_deadline_ticks: DEADLINE_WINDOW,
        },
        non_claims: REQUIRED_TRANSPORT_NON_CLAIMS.to_vec(),
    }
}

fn protocol() -> ProtocolDescriptor {
    ProtocolDescriptor {
        schema: TRANSPORT_PROTOCOL_SCHEMA.to_string(),
        protocol_id: "cross-process-echo".to_string(),
        version: "v1".to_string(),
        alpn: "molten/cross-process-echo/1".to_string(),
        extension_id: "echo-extension".to_string(),
        service_id: "echo-service".to_string(),
        generation: GENERATION,
        listener_limit: 1,
        requested_capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
        ],
        framing: FramingProfile {
            profile_id: "length-delimited-blake3-v1".to_string(),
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

fn descriptor() -> CrossProcessEndpointDescriptor {
    CrossProcessEndpointDescriptor {
        schema: CROSS_PROCESS_ENDPOINT_SCHEMA.to_string(),
        descriptor_ref: DESCRIPTOR_REF.to_string(),
        profile_id: profile().profile_id,
        profile_ref: PROFILE_REF.to_string(),
        protocol_id: protocol().protocol_id,
        protocol_version: protocol().version,
        alpn: protocol().alpn,
        extension_id: protocol().extension_id,
        service_id: protocol().service_id,
        generation: GENERATION,
        public_endpoint_identity: ENDPOINT_IDENTITY.to_string(),
        listener_identity_ref: LISTENER_REF.to_string(),
        expected_peer_context_ref: PEER_CONTEXT_REF.to_string(),
        locator_cohort_ref: LOCATOR_COHORT_REF.to_string(),
        locators: vec![
            EndpointLocator {
                class: EndpointLocatorClass::Ip,
                value: IP_LOCATOR.to_string(),
            },
            EndpointLocator {
                class: EndpointLocatorClass::Relay,
                value: RELAY_LOCATOR.to_string(),
            },
        ],
        disclosure: EndpointDisclosurePolicy {
            explicit_handoff_classes: vec![EndpointLocatorClass::Ip, EndpointLocatorClass::Relay],
            default_readback_redacted: true,
        },
        framing_profile_ref: FRAMING_REF.to_string(),
        resources: EndpointResourceBounds {
            max_sessions: SESSION_LIMIT,
            max_frame_bytes: FRAME_LIMIT,
            max_queued_bytes: QUEUE_BYTE_LIMIT,
            max_inflight_bytes: INFLIGHT_LIMIT,
        },
        validity: EndpointValidityCohort {
            cohort_ref: VALIDITY_COHORT_REF.to_string(),
            not_before_tick: VALID_FROM_TICK,
            expires_at_tick: VALID_UNTIL_TICK,
        },
        non_claims: REQUIRED_TRANSPORT_NON_CLAIMS.to_vec(),
    }
}

fn expected_binding() -> ExpectedEndpointBinding {
    let descriptor = descriptor();
    ExpectedEndpointBinding {
        profile_id: descriptor.profile_id,
        profile_ref: descriptor.profile_ref,
        protocol_id: descriptor.protocol_id,
        protocol_version: descriptor.protocol_version,
        alpn: descriptor.alpn,
        extension_id: descriptor.extension_id,
        service_id: descriptor.service_id,
        generation: descriptor.generation,
        public_endpoint_identity: descriptor.public_endpoint_identity,
        listener_identity_ref: descriptor.listener_identity_ref,
        peer_context_ref: descriptor.expected_peer_context_ref,
        observed_tick: OBSERVED_TICK,
    }
}

fn planned_listener() -> CrossProcessListenerState {
    plan_cross_process_listener(&profile(), &protocol(), &descriptor(), &[]).expect("listener plan")
}

fn ready_listener() -> CrossProcessListenerState {
    let starting = apply_cross_process_listener_command(&planned_listener(), &CrossProcessListenerCommand::Start)
        .expect("listener start")
        .next;
    apply_cross_process_listener_command(
        &starting,
        &CrossProcessListenerCommand::MarkReady(ListenerReadinessObservation::fully_ready()),
    )
    .expect("listener ready")
    .next
}

fn dial_plan() -> EndpointDialPlan {
    admit_endpoint_import(
        &profile(),
        &protocol(),
        &descriptor(),
        &expected_binding(),
        EndpointAdmissionState::fully_active(),
    )
    .expect("endpoint import")
}

fn active_session() -> CrossProcessSessionState {
    let planned =
        plan_cross_process_session(&dial_plan(), SESSION_REF, EndpointParticipantRole::Client).expect("session plan");
    let dialing = apply_cross_process_session_command(&planned, &CrossProcessSessionCommand::BeginDial {
        observed_descriptor_ref: DESCRIPTOR_REF.to_string(),
        callback_generation: GENERATION,
    })
    .expect("begin dial")
    .next;
    apply_cross_process_session_command(&dialing, &CrossProcessSessionCommand::Established {
        observed_peer_context_ref: PEER_CONTEXT_REF.to_string(),
        callback_generation: GENERATION,
    })
    .expect("establish session")
    .next
}

fn participant(role: EndpointParticipantRole, invocation_ref: &str) -> DistinctProcessParticipantEvidence {
    DistinctProcessParticipantEvidence {
        role,
        invocation_ref: invocation_ref.to_string(),
        parent_start_ref: PROFILE_REF.to_string(),
        terminal_ref: SESSION_REF.to_string(),
        cleanup_ref: CLEANUP_REF.to_string(),
        descriptor_ref: DESCRIPTOR_REF.to_string(),
        profile_id: profile().profile_id,
        protocol_id: protocol().protocol_id,
        alpn: protocol().alpn,
        service_id: protocol().service_id,
        generation: GENERATION,
        request_ref: AUTHORITY_REF.to_string(),
        payload_ref: VALIDITY_COHORT_REF.to_string(),
        acknowledgement_ref: VALIDITY_COHORT_REF.to_string(),
        parent_observed_start: true,
        parent_observed_terminal: true,
        parent_observed_exit: true,
        automatic_retry_count: 0,
    }
}

fn distinct_process_evidence() -> DistinctProcessTransportEvidenceInput {
    DistinctProcessTransportEvidenceInput {
        listener: participant(EndpointParticipantRole::Listener, LISTENER_REF),
        client: participant(EndpointParticipantRole::Client, LOCATOR_COHORT_REF),
        handoff_ref: PEER_CONTEXT_REF.to_string(),
        child_handles_distinct: true,
        handoff_observed_before_client_start: true,
        cleanup_succeeded: true,
        same_process_loopback: false,
        child_only_separation_claim: false,
        default_readback_redacted: true,
        payloads_excluded: true,
        accepted_sessions: 1,
        max_sessions: SESSION_LIMIT,
        exchanged_bytes: FRAME_BYTES,
        max_frame_bytes: FRAME_LIMIT,
    }
}
