//! Bundle import/export gates and bounded listener send tests.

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
    assert_eq!(
        sent.operation_ref,
        super::super::super::preflight::delivery::parse_control_ingress_envelope(&sent.envelope_value)
            .expect("envelope")
            .operation_ref
    );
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
    let authority_value = super::super::super::state::storage::read_ledger_artifact(case.root, case.authority_ref)
        .expect("authority value");
    let receive_values = case
        .listener
        .transport_receipt_refs
        .iter()
        .map(|reference| {
            super::super::super::state::storage::read_ledger_artifact(case.root, reference)
                .expect("receive receipt value")
        })
        .collect::<Vec<_>>();
    let receive_value_refs = receive_values.iter().collect::<Vec<_>>();
    let workflow = super::super::super::live::attestation::control_live_workflow_receipt(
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
        &super::super::super::state::storage::read_preserves(
            &state_root,
            &crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::IDENTITY_FILE)
                .expect("identity path"),
        )
        .expect("identity"),
    )
    .expect("parse identity");
    (root, identity)
}

pub(in super::super) fn send_material(
    root: &std::path::Path,
    ticket: &super::super::super::access::entitlements::ControlLiveTicket,
) -> SendMaterial {
    let policy_refs =
        vec![super::super::super::state::storage::local_ref("node-control-policy", "live-send").expect("policy ref")];
    let resource_refs = vec![
        super::super::super::state::storage::local_ref("node-control-resource", "live-send").expect("resource ref"),
    ];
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
    let authority_refs =
        super::super::test_live_authority_refs(root, "peer:external-send", "node:live-send", "status", &policy_refs)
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

#[test]
fn send_reaches_bounded_listener() {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let (root, identity) = init_send_case();
        let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
        let lookup = iroh::address_lookup::memory::MemoryLookup::new();
        let receiver_endpoint = super::super::super::listen::endpoints::live_gossip_endpoint(
            &lookup,
            Some(
                super::super::super::listen::endpoints::stable_live_endpoint_secret(&state_root, &identity)
                    .expect("transport secret"),
            ),
            None,
        )
        .await
        .expect("receiver endpoint");
        let receiver_addr = receiver_endpoint.addr();
        let live_ticket = super::super::super::listen::endpoints::live_ticket_for_bound_endpoint(
            &state_root,
            &identity,
            super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            &receiver_addr,
        )
        .expect("live ticket");
        lookup.add_endpoint_info(receiver_addr);
        let receiver_gossip = iroh_gossip::Gossip::builder().spawn(receiver_endpoint.clone());
        let receiver_router = iroh::protocol::Router::builder(receiver_endpoint)
            .accept(iroh_gossip::ALPN, receiver_gossip.clone())
            .spawn();
        let mut receiver_topic = receiver_gossip
            .subscribe(
                super::super::super::listen::endpoints::control_live_topic_id(
                    super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
                ),
                Vec::new(),
            )
            .await
            .expect("receiver subscribe");
        let material = send_material(&root, &live_ticket);
        let send_input = build_send_input(&root, &live_ticket, &material);
        let sent = super::super::super::live::sending::send_control_live_ingress(&send_input).await.expect("live send");
        assert_sent(&sent);
        let duplicate = super::super::super::live::sending::send_control_live_ingress(&send_input)
            .await
            .expect("duplicate live send");
        assert_duplicate(&sent, &duplicate);
        let listener_input = build_listener_input(&root);
        let listener = super::super::super::listen::endpoints::serve_node_control_live_listener_with_topic(
            &state_root,
            &listener_input,
            &mut receiver_topic,
            super::super::super::listen::endpoints::EndpointIdentityInput {
                node_id: &identity.node_id,
                logical_endpoint_id: &identity.endpoint_id,
                bound_endpoint_id: &live_ticket.live_endpoint_id,
            },
        )
        .await
        .expect("listener drain");
        receiver_router.shutdown().await.expect("receiver shutdown");
        assert_served_case(ServedCase {
            root: &root,
            authority_ref: &material.authority_refs[0],
            ticket_value: &live_ticket.value,
            admission_value: &material.admission.value,
            send_receipt_value: &sent.send_receipt_value,
            listener: &listener,
        });
    });
}

fn snapshot_tree(root: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, u64> {
    const MAX_SNAPSHOT_ENTRIES: usize = 4_096;
    let mut files = std::collections::BTreeMap::new();
    let mut stack = Vec::with_capacity(64);
    stack.push(root.to_path_buf());
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() && stack.len() < MAX_SNAPSHOT_ENTRIES {
                    stack.push(path);
                } else if meta.is_file()
                    && files.len() < MAX_SNAPSHOT_ENTRIES
                    && let Ok(rel) = path.strip_prefix(root)
                {
                    files.insert(rel.to_path_buf(), meta.len());
                }
            }
        }
    }
    files
}

#[test]
fn spoofed_delivered_from_claiming_admitted_peer_rejected_in_memory_with_zero_disk_writes() {
    let (root, identity) = init_send_case();
    let policy_refs =
        vec![super::super::super::state::storage::local_ref("node-control-policy", "spoof-check").expect("policy ref")];
    let resource_refs = vec![
        super::super::super::state::storage::local_ref("node-control-resource", "spoof-check").expect("resource ref"),
    ];
    let ticket = super::super::super::access::issuance::export_control_live_ticket(
        &super::super::super::vocabulary::offers::ControlLiveTicketExportInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            policy_refs: &policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("export ticket");
    let material = send_material(&root, &ticket);

    // Also create an unpinned peer admission (peer_endpoint_id = None) to prove live receive
    // rejects unpinned admissions fail-closed as well.
    let unpinned_admission = super::super::super::access::peering::admit_control_live_peer(
        &super::super::super::vocabulary::offers::ControlLivePeerAdmitInput {
            state_root: &root,
            ticket_value: &ticket.value,
            peer_id: "peer:unpinned-logical",
            peer_endpoint_id: None,
            sequence: 1,
            expires_at: None,
            policy_refs: &policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("unpinned admission");
    let unpinned_authority = super::super::test_live_authority_refs(
        &root,
        "peer:unpinned-logical",
        &identity.node_id,
        "status",
        &policy_refs,
    )
    .expect("unpinned authority");
    let unpinned_request = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &unpinned_authority,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })
    .expect("unpinned request");

    let spoofed_envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &material.request_value,
            from_peer: "peer:external-send",
            to_node: &identity.node_id,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: &material.peer_bootstrap_refs,
            authority_refs: &material.authority_refs,
            policy_refs: &material.policy_refs,
            resource_refs: &material.resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("spoofed envelope");
    let spoofed_bytes = crate::codec::canonical_bytes(&spoofed_envelope.value).expect("spoofed bytes");

    let unpinned_envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &unpinned_request,
            from_peer: "peer:unpinned-logical",
            to_node: &identity.node_id,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: &[unpinned_admission.admission_ref],
            authority_refs: &unpinned_authority,
            policy_refs: &policy_refs,
            resource_refs: &resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("unpinned envelope");
    let unpinned_bytes = crate::codec::canonical_bytes(&unpinned_envelope.value).expect("unpinned bytes");

    let attacker_secret = iroh::SecretKey::from_bytes(&[0x5a; 32]);
    let attacker_delivered_from = format!("iroh:{}", attacker_secret.public());

    // Snapshot every file under `root` BEFORE attacking.
    let before = snapshot_tree(&root);

    // 1. Mismatched QUIC `delivered_from` claiming admitted `peer:external-send` MUST fail closed.
    let spoof_err = super::super::super::live::receiving::receive_control_live_ingress_bytes(
        &super::super::super::vocabulary::requests::ControlLiveIngressReceiveBytesInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            receiver_node: &identity.node_id,
            delivered_from: &attacker_delivered_from,
            bytes: &spoofed_bytes,
        },
    )
    .expect_err("spoofed delivered_from must be rejected");
    let spoof_msg = format!("{spoof_err:?}");
    assert!(spoof_msg.contains("QUIC transport identity"), "{spoof_msg}");

    // 2. Unpinned admission MUST also fail closed.
    let unpinned_err = super::super::super::live::receiving::receive_control_live_ingress_bytes(
        &super::super::super::vocabulary::requests::ControlLiveIngressReceiveBytesInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            receiver_node: &identity.node_id,
            delivered_from: &attacker_delivered_from,
            bytes: &unpinned_bytes,
        },
    )
    .expect_err("unpinned admission must be rejected on live receive");
    let unpinned_msg = format!("{unpinned_err:?}");
    assert!(unpinned_msg.contains("does not pin a QUIC iroh::EndpointId"), "{unpinned_msg}");

    // 3. Garbage bytes from an attacker MUST also fail closed without writing anything.
    super::super::super::live::receiving::receive_control_live_ingress_bytes(
        &super::super::super::vocabulary::requests::ControlLiveIngressReceiveBytesInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            receiver_node: &identity.node_id,
            delivered_from: &attacker_delivered_from,
            bytes: b"not-valid-preserves-flood-payload",
        },
    )
    .expect_err("garbage bytes must be rejected");

    // ZERO disk writes occurred during all 3 unauthenticated attack attempts!
    let after = snapshot_tree(&root);
    assert_eq!(before, after, "unauthenticated live packets MUST perform zero disk writes");
}

#[test]
fn spoofed_packet_over_live_iroh_does_not_terminate_scan_events() {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let (root, identity) = init_send_case();
        let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
        let lookup = iroh::address_lookup::memory::MemoryLookup::new();
        let receiver_endpoint = super::super::super::listen::endpoints::live_gossip_endpoint(
            &lookup,
            Some(
                super::super::super::listen::endpoints::stable_live_endpoint_secret(&state_root, &identity)
                    .expect("transport secret"),
            ),
            None,
        )
        .await
        .expect("receiver endpoint");
        let receiver_addr = receiver_endpoint.addr();
        let live_ticket = super::super::super::listen::endpoints::live_ticket_for_bound_endpoint(
            &state_root,
            &identity,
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
        let mut receiver_topic = receiver_gossip.subscribe(topic_id, Vec::new()).await.expect("receiver subscribe");
        let material = send_material(&root, &live_ticket);

        // 1. An unauthenticated attacker connects and floods spoofed + garbage packets FIRST.
        let attacker_lookup = iroh::address_lookup::memory::MemoryLookup::new();
        attacker_lookup.add_endpoint_info(receiver_addr.clone());
        let attacker_endpoint = super::super::super::listen::endpoints::live_gossip_endpoint(
            &attacker_lookup,
            Some(iroh::SecretKey::from_bytes(&[0x9e; 32])),
            None,
        )
        .await
        .expect("attacker endpoint");
        attacker_lookup.add_endpoint_info(attacker_endpoint.addr());
        let attacker_gossip = iroh_gossip::Gossip::builder().spawn(attacker_endpoint.clone());
        let attacker_router = iroh::protocol::Router::builder(attacker_endpoint)
            .accept(iroh_gossip::ALPN, attacker_gossip.clone())
            .spawn();
        let attacker_topic =
            attacker_gossip.subscribe_and_join(topic_id, vec![receiver_addr.id]).await.expect("attacker join");
        let (attacker_sender, _unused) = attacker_topic.split();
        let spoof_envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
            &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
                request_value: &material.request_value,
                from_peer: "peer:external-send",
                to_node: &identity.node_id,
                topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
                sequence: 99,
                peer_bootstrap_refs: &material.peer_bootstrap_refs,
                authority_refs: &material.authority_refs,
                policy_refs: &material.policy_refs,
                resource_refs: &material.resource_refs,
                evidence_refs: &[],
            },
        )
        .expect("spoof envelope");
        attacker_sender
            .broadcast(crate::codec::canonical_bytes(&spoof_envelope.value).expect("spoof bytes").into())
            .await
            .expect("broadcast spoof");
        attacker_sender
            .broadcast(bytes::Bytes::from_static(b"malformed-1-packet-dos"))
            .await
            .expect("broadcast junk");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        attacker_router.shutdown().await.expect("attacker shutdown");

        // 2. Now the genuine admitted sender transmits its authenticated request.
        let send_input = build_send_input(&root, &live_ticket, &material);
        let sent = super::super::super::live::sending::send_control_live_ingress(&send_input)
            .await
            .expect("legit send");
        assert_sent(&sent);

        // 3. `scan_events` MUST drop the attacker's spoofed + malformed packets in memory without
        //    terminating, then admit and process the genuine sender's request!
        let listener_input = build_listener_input(&root);
        let listener = super::super::super::listen::endpoints::serve_node_control_live_listener_with_topic(
            &state_root,
            &listener_input,
            &mut receiver_topic,
            super::super::super::listen::endpoints::EndpointIdentityInput {
                node_id: &identity.node_id,
                logical_endpoint_id: &identity.endpoint_id,
                bound_endpoint_id: &live_ticket.live_endpoint_id,
            },
        )
        .await
        .expect("listener survives spoofed packets and drains legitimate request");
        receiver_router.shutdown().await.expect("receiver shutdown");

        assert_served_case(ServedCase {
            root: &root,
            authority_ref: &material.authority_refs[0],
            ticket_value: &live_ticket.value,
            admission_value: &material.admission.value,
            send_receipt_value: &sent.send_receipt_value,
            listener: &listener,
        });
    });
}
