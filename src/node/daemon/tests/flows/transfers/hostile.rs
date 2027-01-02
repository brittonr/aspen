//! In-memory rejection and listener survival tests for spoofed and malformed live packets.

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
    debug_assert!(root.is_dir());
    debug_assert!(files.len() <= MAX_SNAPSHOT_ENTRIES);
    files
}

fn build_unpinned_envelope_bytes(
    root: &std::path::Path,
    node_id: &str,
    ticket: &super::super::super::super::access::entitlements::ControlLiveTicket,
    policy_refs: &[String],
) -> Vec<u8> {
    let resource_refs = vec![
        super::super::super::super::store::storage::local_ref(
            "node-control-resource",
            crate::codec::FieldLabel("spoof-check"),
        )
        .expect("resource ref"),
    ];
    let unpinned_admission = super::super::super::super::access::peering::admit_control_live_peer(
        &super::super::super::super::vocabulary::offers::ControlLivePeerAdmitInput {
            state_root: root,
            ticket_value: &ticket.value,
            peer_id: "peer:unpinned-logical",
            peer_endpoint_id: None,
            sequence: 1,
            expires_at: None,
            policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("unpinned admission");
    let unpinned_authority = super::super::super::test_live_authority_refs(
        root,
        super::super::super::LiveAuthoritySpec {
            peer_id: "peer:unpinned-logical",
            node_id: node_id,
            operation: "status",
        },
        policy_refs,
    )
    .expect("unpinned authority");
    let unpinned_request = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &unpinned_authority,
        policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })
    .expect("unpinned request");
    let envelope = super::super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &unpinned_request,
            from_peer: "peer:unpinned-logical",
            to_node: node_id,
            topic: super::super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: &[unpinned_admission.admission_ref],
            authority_refs: &unpinned_authority,
            policy_refs,
            resource_refs: &resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("unpinned envelope");
    let bytes = crate::codec::canonical_bytes(&envelope.value).expect("unpinned bytes");
    debug_assert!(!bytes.is_empty());
    debug_assert!(!envelope.envelope_ref.is_empty());
    bytes
}

fn build_spoofed_envelope_bytes(node_id: &str, material: &super::SendMaterial, sequence: u64) -> Vec<u8> {
    let envelope = super::super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &material.request_value,
            from_peer: "peer:external-send",
            to_node: node_id,
            topic: super::super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence,
            peer_bootstrap_refs: &material.peer_bootstrap_refs,
            authority_refs: &material.authority_refs,
            policy_refs: &material.policy_refs,
            resource_refs: &material.resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("spoofed envelope");
    crate::codec::canonical_bytes(&envelope.value).expect("spoofed bytes")
}

#[derive(Clone, Copy)]
struct ReceivePeer<'a> {
    receiver_node: &'a str,
    delivered_from: &'a str,
}

fn receive_bytes_err(root: &std::path::Path, peer: ReceivePeer<'_>, bytes: &[u8]) -> String {
    let err = super::super::super::super::online::receiving::receive_control_live_ingress_bytes(
        &super::super::super::super::vocabulary::requests::ControlLiveIngressReceiveBytesInput {
            state_root: root,
            topic: super::super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            receiver_node: peer.receiver_node,
            delivered_from: peer.delivered_from,
            bytes,
        },
    )
    .expect_err("hostile packet must fail closed");
    format!("{err:?}")
}

#[test]
fn spoofed_delivered_from_claiming_admitted_peer_rejected_in_memory_with_zero_disk_writes() {
    let (root, identity) = super::init_send_case();
    let policy_refs = vec![
        super::super::super::super::store::storage::local_ref(
            "node-control-policy",
            crate::codec::FieldLabel("spoof-check"),
        )
        .expect("policy ref"),
    ];
    let ticket = super::super::super::super::access::issuance::export_control_live_ticket(
        &super::super::super::super::vocabulary::offers::ControlLiveTicketExportInput {
            state_root: &root,
            topic: super::super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            policy_refs: &policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("export ticket");
    let material = super::send_material(&root, &ticket);
    let spoofed_bytes = build_spoofed_envelope_bytes(&identity.node_id, &material, 1);
    let unpinned_bytes = build_unpinned_envelope_bytes(&root, &identity.node_id, &ticket, &policy_refs);

    let attacker_secret = iroh::SecretKey::from_bytes(&[0x5a; 32]);
    let attacker_delivered_from = format!("iroh:{}", attacker_secret.public());
    let before = snapshot_tree(&root);

    let peer = ReceivePeer {
        receiver_node: &identity.node_id,
        delivered_from: &attacker_delivered_from,
    };
    let spoof_msg = receive_bytes_err(&root, ReceivePeer { ..peer }, &spoofed_bytes);
    assert!(spoof_msg.contains("QUIC transport identity"), "{spoof_msg}");

    let unpinned_msg = receive_bytes_err(&root, ReceivePeer { ..peer }, &unpinned_bytes);
    assert!(unpinned_msg.contains("does not pin a QUIC iroh::EndpointId"), "{unpinned_msg}");

    let _garbage_msg = receive_bytes_err(&root, peer, b"not-valid-preserves-flood-payload");

    let after = snapshot_tree(&root);
    assert_eq!(before, after, "unauthenticated live packets MUST perform zero disk writes");
}

async fn flood_spoofed_and_garbage_packets(
    receiver_addr: &iroh::EndpointAddr,
    topic_id: iroh_gossip::TopicId,
    spoof_bytes: Vec<u8>,
) {
    let attacker_lookup = iroh::address_lookup::memory::MemoryLookup::new();
    attacker_lookup.add_endpoint_info(receiver_addr.clone());
    let attacker_endpoint = super::super::super::super::listen::endpoints::live_gossip_endpoint(
        &attacker_lookup,
        Some(iroh::SecretKey::from_bytes(&[0x9e; 32])),
        None,
    )
    .await
    .expect("attacker endpoint");
    attacker_lookup.add_endpoint_info(attacker_endpoint.addr());
    debug_assert!(!spoof_bytes.is_empty());
    debug_assert_ne!(attacker_endpoint.id(), receiver_addr.id);
    let attacker_gossip = iroh_gossip::Gossip::builder().spawn(attacker_endpoint.clone());
    let attacker_router = iroh::protocol::Router::builder(attacker_endpoint)
        .accept(iroh_gossip::ALPN, attacker_gossip.clone())
        .spawn();
    let attacker_topic =
        attacker_gossip.subscribe_and_join(topic_id, vec![receiver_addr.id]).await.expect("attacker join");
    let (attacker_sender, _unused) = attacker_topic.split();
    attacker_sender.broadcast(spoof_bytes.into()).await.expect("broadcast spoof");
    attacker_sender
        .broadcast(bytes::Bytes::from_static(b"malformed-1-packet-dos"))
        .await
        .expect("broadcast junk");
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    attacker_router.shutdown().await.expect("attacker shutdown");
}

#[test]
fn spoofed_packet_over_live_iroh_does_not_terminate_scan_events() {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let (root, identity) = super::init_send_case();
        let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
        let mut bound = super::bind_test_receiver(&state_root, &identity).await;
        let material = super::send_material(&root, &bound.live_ticket);

        let spoof_bytes = build_spoofed_envelope_bytes(&identity.node_id, &material, 99);
        flood_spoofed_and_garbage_packets(&bound.receiver_addr, bound.topic_id, spoof_bytes).await;

        let send_input = super::build_send_input(&root, &bound.live_ticket, &material);
        let sent = super::super::super::super::online::sending::send_control_live_ingress(&send_input)
            .await
            .expect("legit send");
        super::assert_sent(&sent);

        let listener_input = super::build_listener_input(&root);
        let listener = super::super::super::super::listen::endpoints::serve_node_control_live_listener_with_topic(
            &state_root,
            &listener_input,
            &mut bound.receiver_topic,
            super::super::super::super::listen::endpoints::EndpointIdentityInput {
                node_id: &identity.node_id,
                logical_endpoint_id: &identity.endpoint_id,
                bound_endpoint_id: &bound.live_ticket.live_endpoint_id,
            },
        )
        .await
        .expect("listener survives spoofed packets and drains legitimate request");
        bound.receiver_router.shutdown().await.expect("receiver shutdown");

        super::assert_served_case(super::ServedCase {
            root: &root,
            authority_ref: &material.authority_refs[0],
            ticket_value: &bound.live_ticket.value,
            admission_value: &material.admission.value,
            send_receipt_value: &sent.send_receipt_value,
            listener: &listener,
        });
    });
}
