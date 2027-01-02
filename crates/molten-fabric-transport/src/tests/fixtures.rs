use super::*;

pub(super) const PROFILE_DECLARATION_REF: &str =
    "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const FRAMING_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const AUTHORITY_REF: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
pub(super) const OPERATION_REF: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
pub(super) const REQUEST_REF: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
pub(super) const SESSION_REF: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
pub(super) const STREAM_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const PEER_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const MEMBERSHIP_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(super) const PRINCIPAL_REF: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(super) const TRUST_REF: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
pub(super) const CAPABILITY_REF: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
pub(super) const GENERATION: u64 = 1;
pub(super) const STALE_GENERATION: u64 = 2;
pub(super) const PROFILE_LIMIT: u64 = 16;
pub(super) const FRAME_LIMIT: u64 = 4_096;
pub(super) const DATAGRAM_LIMIT: u64 = 1_024;
pub(super) const QUEUE_BYTE_LIMIT: u64 = 16_384;
pub(super) const INFLIGHT_LIMIT: u64 = 8_192;
pub(super) const DEADLINE_WINDOW: u64 = 64;
pub(super) const INITIAL_TICK: u64 = 10;
pub(super) const DEADLINE_TICK: u64 = INITIAL_TICK + DEADLINE_WINDOW;
pub(super) const INITIAL_CREDIT: u64 = 1_024;
pub(super) const LENGTH_PREFIX_BYTES: u64 = 4;
pub(super) const PAYLOAD: &[u8] = b"bounded-live-iroh-frame";
pub(super) const EXPECTED_EVENT_KINDS: usize = 3;

pub(super) fn test_profile(kind: TransportAdapterKind) -> Profile {
    crate::profile(&TransportProfile {
        schema: TRANSPORT_PROFILE_SCHEMA.to_string(),
        profile_id: kind.as_str().to_string(),
        profile_ref: PROFILE_DECLARATION_REF.to_string(),
        adapter_kind: kind,
        capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
            TransportCapability::Datagrams,
        ],
        limits: TransportLimits {
            max_listeners: PROFILE_LIMIT,
            max_sessions: PROFILE_LIMIT,
            max_streams_per_session: PROFILE_LIMIT,
            max_frame_bytes: FRAME_LIMIT,
            max_datagram_bytes: DATAGRAM_LIMIT,
            max_queued_events: PROFILE_LIMIT,
            max_queued_bytes: QUEUE_BYTE_LIMIT,
            max_inflight_bytes: INFLIGHT_LIMIT,
            operation_deadline_ticks: DEADLINE_WINDOW,
        },
        non_claims: REQUIRED_TRANSPORT_NON_CLAIMS.to_vec(),
    })
    .expect("canonical transport profile")
}

pub(super) fn descriptor() -> ProtocolDescriptor {
    ProtocolDescriptor {
        schema: TRANSPORT_PROTOCOL_SCHEMA.to_string(),
        protocol_id: "echo-protocol".to_string(),
        version: "v1".to_string(),
        alpn: "molten/extension-echo/1".to_string(),
        extension_id: "echo-extension".to_string(),
        service_id: "echo-service".to_string(),
        generation: GENERATION,
        max_listeners: 1,
        requested_capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
            TransportCapability::Datagrams,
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
        profile_ref: PROFILE_DECLARATION_REF.to_string(),
    }
}

pub(super) fn id(reference: &str, generation: u64) -> ScopedTransportId {
    ScopedTransportId {
        opaque_ref: reference.to_string(),
        service_id: "echo-service".to_string(),
        generation,
    }
}

pub(super) fn peer() -> PeerIdentityRefs {
    PeerIdentityRefs {
        transport_identity_ref: PEER_REF.to_string(),
        membership_ref: Some(MEMBERSHIP_REF.to_string()),
        application_principal_ref: Some(PRINCIPAL_REF.to_string()),
        trust_decision_ref: Some(TRUST_REF.to_string()),
        capability_authority_ref: Some(CAPABILITY_REF.to_string()),
        bootstrap_policy_ref: None,
    }
}

pub(super) fn setup_commands() -> [TransportCommand; EXPECTED_EVENT_KINDS] {
    let descriptor = descriptor();
    debug_assert_eq!(descriptor.generation, GENERATION);
    debug_assert!(!descriptor.alpn.is_empty());
    [
        TransportCommand::Register {
            operation_id: OPERATION_REF.to_string(),
            descriptor: descriptor.clone(),
        },
        TransportCommand::OpenSession {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
            alpn: descriptor.alpn,
            direction: SessionDirection::Outbound,
            peer: peer(),
            observed_tick: INITIAL_TICK,
            deadline_tick: DEADLINE_TICK,
        },
        TransportCommand::OpenStream {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
            stream_id: id(STREAM_REF, GENERATION),
            direction: StreamDirection::Bidirectional,
            initial_credit_bytes: INITIAL_CREDIT,
        },
    ]
}

pub(super) fn apply_setup<A: TransportCommandShell>(adapter: &mut A) -> Vec<TransportEventKind> {
    setup_commands()
        .iter()
        .map(|command| {
            adapter
                .execute_command(command)
                .expect("setup command")
                .events
                .first()
                .expect("canonical event")
                .event
                .kind
        })
        .collect()
}

// r[verify molten.fabric_transport.port_contract]
// r[verify molten.fabric_transport.evidence]
#[test]
pub(super) fn canonical_profile_descriptor_and_readback_are_bounded_and_payload_free() {
    let profile = test_profile(TransportAdapterKind::DeterministicSimulation);
    let descriptor = channel_port_descriptor(&profile);
    assert_eq!(descriptor.class, molten_transport_fabric::fabric::FabricPortClass::Transport);
    assert_eq!(descriptor.port_id, FABRIC_TRANSPORT_PORT_ID);
    assert!(
        descriptor
            .authority_requirements
            .contains(&molten_transport_fabric::fabric::FabricAuthority::ProtocolOwnership)
    );
    let profile_text = molten_preserves_shell::to_text(&profile.value).expect("profile text");
    assert!(profile_text.contains("does-not-prove-durable-delivery"));
    assert!(!profile_text.contains("iroh::Connection"));

    let mut adapter = DeterministicAdapter::new(profile).expect("simulated adapter");
    let _events = apply_setup(&mut adapter);
    let status = adapter.status().expect("transport status");
    let status_text = molten_preserves_shell::to_text(&status.value).expect("status text");
    assert_eq!(status.active_protocols, 1);
    assert_eq!(status.active_sessions, 1);
    assert_eq!(status.active_streams, 1);
    assert!(!status_text.contains("bounded-live-iroh-frame"));
    assert!(!status_text.contains("private-key"));
}

// r[verify molten.fabric_transport.live_sim_parity]
// r[verify molten.fabric_transport.final_validation]
#[test]
pub(super) fn live_and_simulated_shells_emit_the_same_adapter_neutral_setup_trace() {
    let mut live = IrohAdapter::new(test_profile(TransportAdapterKind::IrohLive)).expect("Iroh adapter");
    let mut simulated = DeterministicAdapter::new(test_profile(TransportAdapterKind::DeterministicSimulation))
        .expect("simulated adapter");
    let live_trace = apply_setup(&mut live);
    let simulated_trace = apply_setup(&mut simulated);
    assert_eq!(live_trace, simulated_trace);
    assert_eq!(live_trace, vec![
        TransportEventKind::ProtocolRegistered,
        TransportEventKind::SessionEstablished,
        TransportEventKind::StreamOpened,
    ]);
}

// r[verify molten.fabric_transport.live_sim_parity]
// r[verify molten.fabric_transport.final_validation]
#[test]
pub(super) fn shared_adapter_conformance_covers_flow_control_datagrams_cancellation_drain_and_cleanup() {
    let mut live = IrohAdapter::new(test_profile(TransportAdapterKind::IrohLive)).expect("Iroh adapter");
    let mut simulated = DeterministicAdapter::new(test_profile(TransportAdapterKind::DeterministicSimulation))
        .expect("simulated adapter");
    let live_result = run_shared_conformance(&mut live);
    let simulated_result = run_shared_conformance(&mut simulated);
    assert_eq!(live_result, simulated_result);
    assert!(live_result.1.protocols.is_empty());
    assert_eq!(live_result.1.counters.cancellations, 1);
}

/// Runs the shared conformance command sequence, returning the first event kind of each step and
/// the final state.
pub(super) fn run_shared_conformance<A: TransportCommandShell>(
    adapter: &mut A,
) -> (Vec<TransportEventKind>, TransportState) {
    let _setup = apply_setup(adapter);
    let payload_ref = format!("blake3:{}", blake3::hash(PAYLOAD).to_hex());
    let payload_bytes = u64::try_from(PAYLOAD.len()).expect("payload length");
    let descriptor = descriptor();
    let commands = [
        TransportCommand::SendFrame {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
            stream_id: id(STREAM_REF, GENERATION),
            payload_ref: payload_ref.clone(),
            payload_bytes,
            observed_tick: INITIAL_TICK,
        },
        TransportCommand::AcknowledgeFrame {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
            stream_id: id(STREAM_REF, GENERATION),
            payload_bytes,
        },
        TransportCommand::SendDatagram {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
            payload_ref,
            payload_bytes,
            observed_tick: INITIAL_TICK,
        },
        TransportCommand::CompleteDatagram {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
            payload_bytes,
            delivered: true,
        },
        TransportCommand::Cancel {
            operation_id: OPERATION_REF.to_string(),
            target: CancelTarget::Stream {
                session_id: id(SESSION_REF, GENERATION),
                stream_id: id(STREAM_REF, GENERATION),
            },
        },
        TransportCommand::BeginDrain {
            operation_id: OPERATION_REF.to_string(),
            alpn: descriptor.alpn.clone(),
            service_id: descriptor.service_id.clone(),
            generation: GENERATION,
        },
        TransportCommand::CloseSession {
            operation_id: OPERATION_REF.to_string(),
            session_id: id(SESSION_REF, GENERATION),
        },
        TransportCommand::CleanupListener {
            operation_id: OPERATION_REF.to_string(),
            alpn: descriptor.alpn,
            service_id: descriptor.service_id,
            generation: GENERATION,
            cleanup_evidence_ref: REQUEST_REF.to_string(),
        },
    ];
    let mut kinds = Vec::with_capacity(commands.len());
    let mut state = TransportState::default();
    for command in commands {
        let transition = adapter.execute_command(&command).expect("shared conformance command");
        kinds.push(transition.events[0].event.kind);
        state = transition.state;
    }
    debug_assert_eq!(kinds.len(), 8);
    debug_assert!(state.protocols.is_empty());
    (kinds, state)
}
