//! Bundle import/export gates and bounded listener send tests.

mod hostile;

#[test]
fn control_live_workflow_bundle_import_export_gates_bindings() {
    let case = super::super::flows::seeding::flow_case();
    super::super::flows::gatedenials::assert_flow_gate_denials(&case);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("apply runtime");
    let applied = super::super::flows::gatedenials::assert_flow_apply_pass(&case, &runtime);
    super::super::flows::gatedenials::assert_flow_missing_gate(&case, &runtime);
    super::super::flows::gatedenials::assert_flow_send_denial(&case, &runtime);
    super::super::flows::mismatches::assert_flow_import_pass(&case);
    let stale_gate = super::super::flows::mismatches::assert_flow_wrong_topic(&case);
    super::super::flows::mismatches::assert_flow_stale_gate(&case, &runtime, &stale_gate);
    super::super::flows::mismatches::assert_flow_wrong_peer(&case);
    super::super::flows::mismatches::assert_flow_wrong_operation(&case);
    super::super::flows::forgeries::assert_flow_wrong_grant(&case);
    super::super::flows::forgeries::assert_flow_receipts_not_grants(&case, &applied);
    super::super::flows::forgeries::assert_flow_malformed(&case);
}

fn assert_sent(sent: &super::super::super::vocabulary::transits::ControlLiveSend) {
    assert_eq!(crate::journal::artifact_kind(&sent.send_receipt_value), "node-control-live-send-receipt");
    assert!(sent.transport_receipt_ref.is_some());
    let env = super::super::super::checks::delivery::parse_control_ingress_envelope(&sent.envelope_value).expect("env");
    assert_eq!(sent.operation_ref, env.operation_ref);
}

fn assert_duplicate(
    first: &super::super::super::vocabulary::transits::ControlLiveSend,
    duplicate: &super::super::super::vocabulary::transits::ControlLiveSend,
) {
    assert_eq!(duplicate.send_receipt_ref, first.send_receipt_ref);
    assert!(duplicate.duplicate_receipt_ref.is_some());
    assert_eq!(
        crate::journal::artifact_kind(duplicate.duplicate_receipt_value.as_ref().expect("duplicate receipt")),
        "node-control-live-send-duplicate-receipt"
    );
}

struct ServedCase<'a> {
    root: &'a std::path::Path,
    authority_ref: &'a str,
    ticket_value: &'a preserves::IOValue,
    admission_value: &'a preserves::IOValue,
    send_receipt_value: &'a preserves::IOValue,
    listener: &'a super::super::super::vocabulary::transits::ControlLiveServe,
}

fn assert_served_case(case: ServedCase<'_>) {
    assert_eq!(case.listener.service.decision, "pass");
    assert_eq!(case.listener.service.processed_request_refs.len(), 1);
    assert_eq!(case.listener.transport_receipt_refs.len(), 1);
    assert!(case.listener.observed_events > 0);
    let read =
        |r: &str| super::super::super::store::storage::read_ledger_artifact(case.root, r).expect("ledger artifact");
    let authority_value = read(case.authority_ref);
    let receive_values: Vec<_> = case.listener.transport_receipt_refs.iter().map(|r| read(r)).collect();
    let receive_value_refs: Vec<_> = receive_values.iter().collect();
    let workflow = super::super::super::online::attestation::control_live_workflow_receipt(
        &super::super::super::vocabulary::bundling::ControlLiveWorkflowInput {
            state_root: Some(case.root),
            receiver_ticket_value: case.ticket_value,
            peer_admission_value: case.admission_value,
            authority_grant_value: &authority_value,
            send_receipt_value: case.send_receipt_value,
            receive_receipt_values: &receive_value_refs,
            listener_receipt_value: Some(&case.listener.listener_receipt_value),
            service_receipt_value: &case.listener.service.service_receipt_value,
        },
    )
    .expect("workflow receipt");
    assert_eq!(workflow.decision, "pass");
    assert_eq!(crate::journal::artifact_kind(&workflow.receipt_value), "node-control-live-workflow-receipt");
}

pub(in super::super) struct SendMaterial {
    policy_refs: Vec<String>,
    resource_refs: Vec<String>,
    peer_bootstrap_refs: Vec<String>,
    authority_refs: Vec<String>,
    pub(in super::super) admission: super::super::super::access::entitlements::ControlLivePeerAdmission,
    request_value: preserves::IOValue,
}

pub(in super::super) fn init_send_case() -> (std::path::PathBuf, crate::credential::Identity) {
    let root = super::super::services::fixtures::temp_dir("node-control-live-send");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:live-send",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
    let identity = crate::credential::parse_identity(
        &super::super::super::store::storage::read_preserves(
            &state_root,
            &crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::IDENTITY_FILE)
                .expect("identity path"),
        )
        .expect("identity"),
    )
    .expect("parse identity");
    debug_assert_eq!(identity.node_id, "node:live-send");
    debug_assert!(!identity.identity_ref.is_empty());
    (root, identity)
}

pub(in super::super) fn send_material(
    root: &std::path::Path,
    ticket: &super::super::super::access::entitlements::ControlLiveTicket,
) -> SendMaterial {
    let lr = super::super::super::store::storage::local_ref;
    let lbl = crate::codec::FieldLabel("live-send");
    let policy_refs = vec![lr("node-control-policy", lbl).expect("policy ref")];
    let resource_refs = vec![lr("node-control-resource", lbl).expect("resource ref")];
    let loopback_endpoint =
        super::super::super::listen::listening::loopback_sender_endpoint_id(root).expect("loopback sender endpoint");
    let admission = super::super::super::access::peering::admit_control_live_peer(
        &super::super::super::vocabulary::offers::ControlLivePeerAdmitInput {
            state_root: root,
            ticket_value: &ticket.value,
            peer_id: "peer:external-send",
            peer_endpoint_id: Some(&loopback_endpoint),
            sequence: 1,
            expires_at: None,
            policy_refs: &policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("peer admission");
    let peer_bootstrap_refs = vec![admission.admission_ref.clone()];
    let authority_refs = super::super::test_live_authority_refs(
        root,
        super::super::LiveAuthoritySpec {
            peer_id: "peer:external-send",
            node_id: "node:live-send",
            operation: "status",
        },
        &policy_refs,
    )
    .expect("authority grant ref");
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
    debug_assert!(!peer_bootstrap_refs.is_empty());
    debug_assert!(!authority_refs.is_empty());
    SendMaterial {
        policy_refs,
        resource_refs,
        peer_bootstrap_refs,
        authority_refs,
        admission,
        request_value,
    }
}

pub(in super::super) fn build_send_input<'a>(
    root: &'a std::path::Path,
    ticket: &'a super::super::super::access::entitlements::ControlLiveTicket,
    material: &'a SendMaterial,
) -> super::super::super::vocabulary::offers::ControlLiveSendInput<'a> {
    super::super::super::vocabulary::offers::ControlLiveSendInput {
        state_root: Some(root),
        request_value: &material.request_value,
        receiver_ticket_value: &ticket.value,
        from_peer: "peer:external-send",
        sequence: 1,
        expected_operation_ref: None,
        expected_receiver_node: None,
        expected_topic: None,
        expected_endpoint: None,
        topology_profile: None,
        transport_profile: None,
        max_attempts: super::super::super::vocabulary::settings::DEFAULT_CONTROL_LIVE_SEND_ATTEMPTS,
        peer_bootstrap_refs: &material.peer_bootstrap_refs,
        authority_refs: &material.authority_refs,
        policy_refs: &material.policy_refs,
        resource_refs: &material.resource_refs,
        evidence_refs: &[],
        join_timeout_ms: 10_000,
        bind_addr: None,
    }
}

fn build_listener_input(
    root: &std::path::Path,
) -> super::super::super::vocabulary::requests::ControlLiveServeInput<'_> {
    super::super::super::vocabulary::requests::ControlLiveServeInput {
        state_root: root,
        topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_events: 8,
        event_timeout_ms: 1_000,
        max_requests_per_tick: 1,
        supervisor_policy_value: None,
        bind_addr: None,
    }
}

struct BoundTestReceiver {
    receiver_addr: iroh::EndpointAddr,
    live_ticket: super::super::super::access::entitlements::ControlLiveTicket,
    receiver_router: iroh::protocol::Router,
    receiver_topic: iroh_gossip::api::GossipTopic,
    topic_id: iroh_gossip::TopicId,
}

async fn bind_test_receiver(
    state_root: &crate::node_state::DirectoryRoot,
    identity: &crate::credential::Identity,
) -> BoundTestReceiver {
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let receiver_endpoint = super::super::super::listen::endpoints::live_gossip_endpoint(
        &lookup,
        Some(
            super::super::super::listen::endpoints::stable_live_endpoint_secret(state_root, identity)
                .expect("transport secret"),
        ),
        None,
    )
    .await
    .expect("receiver endpoint");
    let receiver_addr = receiver_endpoint.addr();
    let live_ticket = super::super::super::listen::endpoints::live_ticket_for_bound_endpoint(
        state_root,
        identity,
        super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        &receiver_addr,
    )
    .expect("live ticket");
    lookup.add_endpoint_info(receiver_addr.clone());
    let receiver_gossip = iroh_gossip::Gossip::builder().spawn(receiver_endpoint.clone());
    let receiver_router = iroh::protocol::Router::builder(receiver_endpoint)
        .accept(iroh_gossip::ALPN, receiver_gossip.clone())
        .spawn();
    let topic_id = super::super::super::listen::endpoints::control_live_topic_id(
        super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
    );
    let receiver_topic = receiver_gossip.subscribe(topic_id, Vec::new()).await.expect("receiver subscribe");
    debug_assert!(!live_ticket.ticket_ref.is_empty());
    debug_assert!(!live_ticket.address_refs.is_empty());
    BoundTestReceiver {
        receiver_addr,
        live_ticket,
        receiver_router,
        receiver_topic,
        topic_id,
    }
}

#[test]
fn send_reaches_bounded_listener() {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let (root, identity) = init_send_case();
        let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
        let mut bound = bind_test_receiver(&state_root, &identity).await;
        let material = send_material(&root, &bound.live_ticket);
        let send_input = build_send_input(&root, &bound.live_ticket, &material);
        let sent = crate::daemon_core::send_control_live_ingress(&send_input).await.expect("live send");
        assert_sent(&sent);
        let duplicate = crate::daemon_core::send_control_live_ingress(&send_input).await.expect("duplicate live send");
        assert_duplicate(&sent, &duplicate);
        let listener = super::super::super::listen::endpoints::serve_node_control_live_listener_with_topic(
            &state_root,
            &build_listener_input(&root),
            &mut bound.receiver_topic,
            super::super::super::listen::endpoints::EndpointIdentityInput {
                node_id: &identity.node_id,
                logical_endpoint_id: &identity.endpoint_id,
                bound_endpoint_id: &bound.live_ticket.live_endpoint_id,
            },
        )
        .await
        .expect("listener drain");
        bound.receiver_router.shutdown().await.expect("receiver shutdown");
        assert_served_case(ServedCase {
            root: &root,
            authority_ref: &material.authority_refs[0],
            ticket_value: &bound.live_ticket.value,
            admission_value: &material.admission.value,
            send_receipt_value: &sent.send_receipt_value,
            listener: &listener,
        });
    });
}
