//! Iroh loopback and service delivery tests.

#[tokio::test]
async fn control_live_iroh_loopback_delivers_to_durable_inbox() {
    // r[verify molten.node.cap_std_async_authority]
    type IngressIn<'a> = super::super::super::vocabulary::requests::ControlLiveLoopbackInput<'a>;
    type ServeIn<'a> = super::super::super::vocabulary::requests::ControlServeInput<'a>;
    let topic = super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC;
    let local_ref = super::super::super::store::storage::local_ref;
    let root =
        crate::test_support::process_workspace("node_control_live_iroh").expect("create isolated async node workspace");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:live-ingress",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let policy_refs =
        vec![local_ref("node-control-policy", crate::codec::FieldLabel("live-ingress")).expect("policy ref")];
    let authority_refs = super::super::test_live_authority_refs(
        &root,
        super::super::LiveAuthoritySpec {
            peer_id: "peer:live",
            node_id: "node:live-ingress",
            operation: "status",
        },
        &policy_refs,
    )
    .expect("authority grant ref");
    let resource_refs =
        vec![local_ref("node-control-resource", crate::codec::FieldLabel("live-ingress")).expect("resource ref")];
    let peer_bootstrap_refs = super::super::test_live_peer_bootstrap_refs(
        &root,
        super::super::LivePeerSpec {
            peer_id: "peer:live",
            topic: topic,
        },
        &policy_refs,
    )
    .expect("peer admission");
    let request_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })
    .expect("status request");

    let live = super::super::super::online::publishing::control_live_iroh_loopback(&IngressIn {
        state_root: &root,
        request_value: &request_value,
        from_peer: "peer:live",
        to_node: "node:live-ingress",
        topic,
        sequence: 1,
        peer_bootstrap_refs: &peer_bootstrap_refs,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })
    .await
    .expect("live loopback");
    assert!(live.has_enqueued);
    assert_eq!(crate::journal::artifact_kind(&live.publish_receipt_value), "node-control-live-transport-receipt");
    assert_eq!(crate::journal::artifact_kind(&live.receive_receipt_value), "node-control-live-transport-receipt");

    let served = super::super::super::ops::serving::serve_control(&ServeIn {
        state_root: &root,
        topic,
        max_ticks: 1,
        tick_interval_ms: super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: 1,
        supervisor_policy_value: None,
        stop_marker: None,
    })
    .expect("serve live ingress");
    assert_eq!(served.decision, "pass");
    assert_eq!(served.processed_request_refs.len(), 1);
}

#[test]
fn control_service_delivers_ingress_and_dispatches_through_loop() {
    let root = super::super::services::fixtures::temp_dir("node-control-service-ingress");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:service-ingress",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    publish_status_ingress(&root);

    let served = super::super::super::ops::serving::serve_control(
        &super::super::super::vocabulary::requests::ControlServeInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_ticks: 1,
            tick_interval_ms: super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
            max_requests_per_tick: 4,
            supervisor_policy_value: None,
            stop_marker: None,
        },
    )
    .expect("serve ingress");
    assert_eq!(
        served.decision,
        "pass",
        "{}",
        crate::codec::to_text(&served.service_receipt_value).expect("service receipt text")
    );
    assert_eq!(served.heartbeat_receipt_refs.len(), 1);
    assert_eq!(served.ingress_receipt_refs.len(), 1);
    assert_eq!(served.loop_receipt_refs.len(), 1);
    assert_eq!(served.processed_request_refs.len(), 1);
    assert_eq!(crate::journal::artifact_kind(&served.service_receipt_value), "node-control-service-run-receipt");
    let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
    let control_value = super::super::super::store::storage::read_preserves(
        &state_root,
        &super::super::super::store::paths::control_outbox_receipt_path(&served.processed_request_refs[0])
            .expect("control receipt path"),
    )
    .expect("read served control receipt");
    let control = crate::kernel::parse_control_receipt(&control_value).expect("parse served control");
    assert_eq!(control.decision, "pass");
}

pub(in super::super) fn publish_status_ingress(root: &std::path::Path) {
    let authority_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-authority",
            crate::codec::FieldLabel("service-ingress"),
        )
        .expect("authority ref"),
    ];
    let policy_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-policy",
            crate::codec::FieldLabel("service-ingress"),
        )
        .expect("policy ref"),
    ];
    let resource_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-resource",
            crate::codec::FieldLabel("service-ingress"),
        )
        .expect("resource ref"),
    ];
    let peer_bootstrap_refs = vec![
        super::super::super::store::storage::local_ref("peer-bootstrap", crate::codec::FieldLabel("peer:service"))
            .expect("bootstrap ref"),
    ];
    let request_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })
    .expect("status request");
    let envelope = super::super::super::stamping::ingresses::control_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &request_value,
            from_peer: "peer:service",
            to_node: "node:service-ingress",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: &peer_bootstrap_refs,
            authority_refs: &authority_refs,
            policy_refs: &policy_refs,
            resource_refs: &resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("ingress envelope");
    debug_assert!(!envelope.envelope_ref.is_empty());
    debug_assert!(!envelope.operation_ref.is_empty());
    super::super::super::checks::delivery::publish_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressPublishInput {
            state_root: root,
            envelope_value: &envelope.value,
        },
    )
    .expect("publish ingress");
}

#[test]
fn control_service_duplicate_lock_denies_before_side_effects() {
    let root = super::super::services::fixtures::temp_dir("node-control-service-duplicate");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:service-duplicate",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
    let startup = super::super::super::store::leases::current_startup_receipt(&state_root).expect("startup");
    let identity = crate::credential::parse_identity(
        &super::super::super::store::storage::read_preserves(
            &state_root,
            &crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::IDENTITY_FILE)
                .expect("identity path"),
        )
        .expect("identity"),
    )
    .expect("parse identity");
    let service_run_ref = super::super::super::store::storage::local_ref(
        "node-control-service-run",
        crate::codec::FieldLabel("already-active"),
    )
    .expect("service run ref");
    let lock_value = super::super::super::stamping::services::service_lock_value(
        &super::super::super::stamping::services::ServiceLockValueInput {
            startup_receipt_ref: &startup.receipt_ref,
            node_id: &identity.node_id,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_ticks: 1,
            max_requests_per_tick: 1,
            service_run_ref: &service_run_ref,
            is_native_hosting_selected: false,
        },
    )
    .expect("service lock");
    super::super::super::store::storage::write_preserves(
        &state_root,
        &crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)
            .expect("service lock path"),
        &lock_value,
    )
    .expect("write service lock");
    let request = super::super::super::lifecycle::running::status_request().expect("status request");
    super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &root,
            request_value: &request.value,
        },
    )
    .expect("submit pending request");

    // r[verify molten.node.control_service_denied_run_pacing]
    let clock = super::super::support::clock::ManualWait::new();
    let interval_ms = super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS;
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 1,
            tick_interval_ms: interval_ms,
        }),
        &clock,
    )
    .expect("duplicate denial");
    assert_eq!(served.decision, "deny");
    assert_eq!(served.ticks, 0);
    assert_eq!(clock.now(), interval_ms, "a pending request does not end the denied run's wait");
    assert!(served.processed_request_refs.is_empty());
    assert!(
        super::super::super::store::leases::next_pending_control_request(&root)
            .expect("pending scan")
            .is_some()
    );
    let text = crate::codec::to_text(&served.service_receipt_value).expect("service receipt text");
    assert!(text.contains("already active"));
}
