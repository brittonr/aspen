use super::*;

// r[verify molten.fabric_transport.live_sim_parity]
// r[verify molten.fabric_transport.final_validation]
#[tokio::test]
pub(super) async fn live_iroh_loopback_exchanges_a_bounded_frame_without_leaking_adapter_handles() {
    let mut adapter = IrohAdapter::new(test_profile(TransportAdapterKind::IrohLive)).expect("Iroh adapter");
    let _events = apply_setup(&mut adapter);
    let result = adapter
        .live_loopback_frame(LoopbackFrameInput {
            session_id: &id(SESSION_REF, GENERATION),
            stream_id: &id(STREAM_REF, GENERATION),
            operation_id: OPERATION_REF,
            alpn: &descriptor().alpn,
            payload: PAYLOAD,
            observed_tick: INITIAL_TICK,
        })
        .await
        .expect("live Iroh loopback");
    let expected_ref = format!("blake3:{}", blake3::hash(PAYLOAD).to_hex());
    assert_eq!(result.echoed_payload_ref, expected_ref);
    assert!(result.remote_transport_identity_ref.starts_with("blake3:"));
    assert_eq!(result.submitted.events[0].event.kind, TransportEventKind::FrameSubmitted);
    assert_eq!(result.acknowledged.events[0].event.kind, TransportEventKind::FrameAcknowledged);
    assert_eq!(adapter.state().sessions[SESSION_REF].inflight_bytes, 0);
}

// r[verify molten.modularity.fabric_boundary.adapters.transport_error]
// r[verify molten.fabric_transport.failure_semantics]
// r[verify molten.fabric_transport.final_validation]
#[test]
pub(super) fn deterministic_partition_after_submission_reports_uncertainty_without_retry() {
    let mut adapter = DeterministicAdapter::new(test_profile(TransportAdapterKind::DeterministicSimulation))
        .expect("simulated adapter");
    let _events = apply_setup(&mut adapter);
    let payload_ref = format!("blake3:{}", blake3::hash(PAYLOAD).to_hex());
    let send = TransportCommand::SendFrame {
        operation_id: OPERATION_REF.to_string(),
        session_id: id(SESSION_REF, GENERATION),
        stream_id: id(STREAM_REF, GENERATION),
        payload_ref,
        payload_bytes: u64::try_from(PAYLOAD.len()).expect("payload length"),
        observed_tick: INITIAL_TICK,
    };
    let submitted = adapter.execute_command(&send).expect("submit frame");
    assert_eq!(submitted.events[0].event.delivery, DeliveryOutcome::Pending);
    let failed = adapter.execute_with_fault(&send, Some(SimulatedFault::Partition)).expect("partition evidence");
    assert_eq!(failed.events[0].event.delivery, DeliveryOutcome::Uncertain);
    assert_eq!(failed.events[0].event.retry, RetryDisposition::UnsafeWithoutReconciliation);
    assert_eq!(failed.state.counters.failures, 1);
}

// r[verify molten.modularity.fabric_boundary.validation]
// r[verify molten.fabric_transport.session_streams]
// r[verify molten.fabric_transport.protocol_registration]
#[test]
pub(super) fn registered_effect_port_routes_only_exact_profile_generation_and_known_request() {
    let (binding, mut port, effect) = registered_port_fixture();
    let mut stale = effect.clone();
    stale.generation = molten_core::system_extension::Generation::new(STALE_GENERATION);
    assert!(
        port.route_effect(&binding, &stale).is_err(),
        "stale generation must deny before consuming the request"
    );

    let output = port.route_effect(&binding, &effect).expect("route transport effect");
    assert!(output.output_ref.starts_with("blake3:"));
    assert_eq!(port.adapter().state().protocols.len(), 1);

    let mut unknown = effect;
    unknown.request_ref = OPERATION_REF.to_string();
    assert!(port.route_effect(&binding, &unknown).is_err());
}

// r[verify molten.runtime_spine.admission_and_capability_hardening]
#[test]
pub(super) fn registered_effect_port_denies_replay_of_a_routed_request() {
    let (binding, mut port, effect) = registered_port_fixture();
    port.route_effect(&binding, &effect).expect("first route");
    let replay = port.route_effect(&binding, &effect).expect_err("second route of the same request must deny");
    assert!(replay.to_string().contains("replay"), "{replay}");
    assert_eq!(port.adapter().state().protocols.len(), 1);
}

pub(super) fn registered_port_fixture() -> (
    molten_transport_fabric::fabric::CanonicalPortBinding,
    RegisteredChannelEffectPort<DeterministicAdapter>,
    molten_core::system_extension::TypedEffectRequest,
) {
    let profile = test_profile(TransportAdapterKind::DeterministicSimulation);
    let descriptor = channel_port_descriptor(&profile);
    let binding = molten_transport_fabric::fabric::resolve_canonical_port_binding(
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
    .expect("transport binding");
    let context = ExtensionContext::from_test_snapshot("echo-service", GENERATION, &profile);
    let adapter = DeterministicAdapter::new(profile.clone()).expect("simulated adapter");
    let mut port = RegisteredChannelEffectPort::new(adapter, context, profile).expect("registered port");
    port.register(REQUEST_REF.to_string(), setup_commands()[0].clone())
        .expect("register transport request");
    let effect = molten_core::system_extension::TypedEffectRequest {
        target: molten_core::system_extension::EffectTarget::FabricPort(binding.binding.key.clone()),
        operation: "register-protocol".to_string(),
        input_schema_ref: TRANSPORT_COMMAND_SCHEMA.to_string(),
        output_schema_ref: TRANSPORT_EVENT_SCHEMA.to_string(),
        request_ref: REQUEST_REF.to_string(),
        generation: molten_core::system_extension::Generation::new(GENERATION),
        incarnation: molten_core::system_extension::Incarnation::new(0),
        accounted_bytes: 0,
    };
    debug_assert_eq!(effect.request_ref, REQUEST_REF);
    debug_assert_eq!(effect.generation.get(), GENERATION);
    (binding, port, effect)
}

// r[verify molten.fabric_transport.flow_control]
// r[verify molten.fabric_transport.identity_separation]
#[test]
pub(super) fn extension_context_and_outer_frame_validation_fail_closed() {
    let profile = test_profile(TransportAdapterKind::DeterministicSimulation);
    let context = ExtensionContext::from_test_snapshot("echo-service", GENERATION, &profile);
    let command = setup_commands()[0].clone();
    assert!(context.admit_command(&profile, &command, 0).is_ok());

    let stale = TransportCommand::Register {
        operation_id: OPERATION_REF.to_string(),
        descriptor: ProtocolDescriptor {
            generation: STALE_GENERATION,
            ..descriptor()
        },
    };
    assert!(context.admit_command(&profile, &stale, 0).is_err());

    let declared_ref = format!("blake3:{}", blake3::hash(PAYLOAD).to_hex());
    let wrong_ref = OPERATION_REF;
    let issues = validate_outer_frame(
        &profile.profile,
        molten_core::fabric_transport::OuterFrameRefs {
            declared_ref: &declared_ref,
            actual_ref: wrong_ref,
        },
        u64::try_from(PAYLOAD.len()).expect("payload length"),
    )
    .expect_err("mismatched frame identity must deny");
    assert!(issues.contains(&TransportIssue::PayloadRefMismatch));
}
