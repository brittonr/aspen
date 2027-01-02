use super::*;

pub(super) fn registered_direct_stream_fixture()
-> (Registered, molten_transport_fabric::fabric::CanonicalPortBinding, RegisteredStreamRequest) {
    let mut profile_input = test_profile().profile;
    profile_input.profile_id = DIRECT_LAN_STREAM_PROFILE.to_string();
    profile_input.limits.max_sessions = 1;
    profile_input.limits.max_streams_per_session = 1;
    let live_profile = crate::profile(&profile_input).expect("direct profile");
    let mut bindings = fake_bindings();
    let remote_id = iroh::SecretKey::from_bytes(&[LISTENER_SECRET_BYTE; IROH_SECRET_KEY_BYTES]).public();
    bindings.public_endpoint_identity = format!("iroh:{remote_id}");
    bindings.resources.max_sessions = 1;
    let endpoint = endpoint(&live_profile.profile, &protocol(), &bindings).expect("direct endpoint");
    let client = IrohClientConfig {
        capability: capability(CLIENT_SECRET_BYTE, CLIENT_CAPABILITY_REF),
        bind_addr: bind_addr(),
        expected: expected(&endpoint),
        endpoint,
        admission: EndpointAdmissionState::fully_active(),
        timeout: std::time::Duration::from_secs(TEST_TIMEOUT_SECONDS),
    };
    let context = ExtensionContext::from_test_snapshot(&protocol().service_id, GENERATION, &live_profile);
    let port = Registered::new(context, live_profile.clone(), protocol(), client).expect("direct effect port");
    let request = RegisteredStreamRequest {
        peer: DirectPeerBinding {
            endpoint_id: remote_id.to_string(),
            peer_context_ref: PEER_CONTEXT_REF.to_string(),
            service_id: protocol().service_id,
            alpn: protocol().alpn,
            generation: GENERATION,
            remote_role: EndpointParticipantRole::Listener,
        },
        bounds: DirectStreamBounds {
            max_connections: 1,
            max_frame_bytes: FRAME_LIMIT,
            max_total_bytes: FRAME_LIMIT,
            max_frames: DEADLINE_WINDOW,
            max_buffered_bytes: 6 * FRAME_LIMIT + 1024,
            idle_timeout_ms: 100,
            total_timeout_ms: 1000,
            cleanup_timeout_ms: 1000,
        },
        operation: DirectStreamRequest {
            request_ref: AUTHORITY_REF.to_string(),
            operation_ref: AUTHORITY_REF.to_string(),
            resource_ref: VALIDITY_REF.to_string(),
            generation: GENERATION,
        },
        clock: std::time::Instant::now,
    };
    debug_assert_eq!(live_profile.profile.profile_id, DIRECT_LAN_STREAM_PROFILE);
    debug_assert_eq!(request.bounds.max_connections, 1);
    (port, effect_binding(&live_profile), request)
}

// r[verify molten.fabric_transport.direct_lan]
#[test]
pub(super) fn registered_direct_stream_ordinary_route_cannot_report_socket_completion() {
    let (mut port, binding, _) = registered_direct_stream_fixture();
    let (session_id, stream_id) = effect_port_ids();
    for (request_ref, operation, command) in setup_commands(&session_id, &stream_id).into_iter().take(2) {
        port.register(request_ref.to_string(), command, None).expect("register control setup");
        port.route_effect(
            &binding,
            &effect_request(&binding, EffectCall {
                operation,
                request_ref,
                accounted_bytes: 0,
            }),
        )
        .expect("route control setup");
    }
    let (request_ref, operation, command) = setup_commands(&session_id, &stream_id)[2].clone();
    port.register(request_ref.to_string(), command, None).expect("register direct stream");
    let before = port.adapter().state().clone();
    let error = port
        .route_effect(
            &binding,
            &effect_request(&binding, EffectCall {
                operation,
                request_ref,
                accounted_bytes: 0,
            }),
        )
        .expect_err("ordinary routing cannot complete a protected stream without a service");
    assert_eq!(
        error,
        molten_transport_fabric::fabric::BoundaryError::malformed("direct stream effect requires proxy_stream")
    );
    assert_eq!(port.adapter().state(), &before, "denial must precede the OpenStream transition");
    assert!(port.latest_frame_evidence().is_none());
}

pub(super) struct UnreachableProtectedService;

impl ProtectedSocketService for UnreachableProtectedService {
    fn authorize(
        &mut self,
        _: GatedInbound,
        _: &DirectStreamRequest,
    ) -> molten_transport_fabric::fabric::BoundaryResult<String> {
        panic!("crossed operation reached authority dispatch");
    }

    fn check_current(
        &mut self,
        _: &crate::direct::AdmittedOperation,
    ) -> molten_transport_fabric::fabric::BoundaryResult<()> {
        panic!("crossed operation reached current-authority dispatch");
    }

    async fn open(
        &mut self,
        _: &crate::direct::AdmittedOperation,
    ) -> molten_transport_fabric::fabric::BoundaryResult<tokio::net::UnixStream> {
        panic!("crossed operation opened a protected socket");
    }
}

// r[verify molten.fabric_transport.direct_lan]
#[tokio::test]
pub(super) async fn registered_direct_stream_crossed_operation_denies_before_control_apply() {
    let (mut port, binding, mut request) = registered_direct_stream_fixture();
    let (session_id, stream_id) = effect_port_ids();
    for (setup_ref, setup_operation, setup_command) in setup_commands(&session_id, &stream_id).into_iter().take(2) {
        port.register(setup_ref.to_string(), setup_command, None).expect("register control setup");
        port.route_effect(
            &binding,
            &effect_request(&binding, EffectCall {
                operation: setup_operation,
                request_ref: setup_ref,
                accounted_bytes: 0,
            }),
        )
        .expect("route control setup");
    }
    let (request_ref, operation, command) = setup_commands(&session_id, &stream_id)[2].clone();
    port.register(request_ref.to_string(), command, None).expect("register direct stream");
    request.operation.operation_ref = WRONG_REF.to_string();
    let before = port.adapter().state().clone();
    let (_cancel, cancellation) = tokio::sync::watch::channel(false);
    let error = port
        .proxy_stream(
            &binding,
            &effect_request(&binding, EffectCall {
                operation,
                request_ref,
                accounted_bytes: 0,
            }),
            request,
            &mut UnreachableProtectedService,
            cancellation,
        )
        .await
        .expect_err("crossed operation must deny before opening the control stream");
    assert_eq!(error, molten_transport_fabric::fabric::BoundaryError::malformed("direct stream operation mismatch"));
    assert_eq!(port.adapter().state(), &before, "crossed operation must not apply any transport transition");
}

// r[verify molten.fabric_transport.direct_stream_bounds]
#[tokio::test]
pub(super) async fn dropped_registered_direct_stream_request_cannot_dispatch_again() {
    let (mut port, binding, request) = registered_direct_stream_fixture();
    let (session_id, stream_id) = effect_port_ids();
    for (setup_ref, setup_operation, setup_command) in setup_commands(&session_id, &stream_id).into_iter().take(2) {
        port.register(setup_ref.to_string(), setup_command, None).expect("register control setup");
        port.route_effect(
            &binding,
            &effect_request(&binding, EffectCall {
                operation: setup_operation,
                request_ref: setup_ref,
                accounted_bytes: 0,
            }),
        )
        .expect("route control setup");
    }
    let (request_ref, operation, command) = setup_commands(&session_id, &stream_id)[2].clone();
    port.register(request_ref.to_string(), command, None).expect("register direct stream");
    let effect = effect_request(&binding, EffectCall {
        operation,
        request_ref,
        accounted_bytes: 0,
    });
    let (_owner, cancellation) = tokio::sync::watch::channel(false);
    let mut service = UnreachableProtectedService;
    let started = std::time::Instant::now();
    {
        let run = port.proxy_stream(&binding, &effect, request.clone(), &mut service, cancellation);
        tokio::pin!(run);
        std::future::poll_fn(|context| {
            assert!(
                run.as_mut().poll(context).is_pending(),
                "network operation unexpectedly completed on its first poll"
            );
            std::task::Poll::Ready(())
        })
        .await;
        // Drop the actual future while dial is pending, after admission has
        // consumed the request but before a terminal result can be retained.
    }
    let dropped_after = started.elapsed();
    let quarantined = port.adapter().state().clone();
    let (_retry_owner, cancellation) = tokio::sync::watch::channel(false);
    let generation = request.operation.generation;
    let error = port
        .proxy_stream(&binding, &effect, request, &mut service, cancellation)
        .await
        .expect_err("lost terminal result allowed duplicate registered dispatch");
    assert!(matches!(error, molten_transport_fabric::fabric::BoundaryError::MalformedObservation { .. }));
    assert_eq!(port.adapter().state(), &quarantined, "replay mutated an already consumed stream");
    println!(
        "direct-stream-cancellation-observation {}",
        serde_json::json!({
            "case": "registered-dial-outer-drop", "generation": generation,
            "dropped_after_us": dropped_after.as_micros(), "terminal_receipt": null,
            "independent_protected_effect_bytes": 0, "duplicate_dispatches": 0,
            "cleanup_observed": false, "unfinished_resources": ["consumed-registered-control-stream"],
        })
    );
}
