//! Two real local nodes bound to iroh gossip, with admitted peers and `gate` grants in both
//! directions.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use n0_future::StreamExt;

use super::super::support::*;

pub(super) struct LiveNodeHarness {
    pub(super) ticket: crate::daemon_core::ControlLiveTicket,
    pub(super) topic: iroh_gossip::api::GossipTopic,
    router: iroh::protocol::Router,
}

struct LiveDirectionEvidenceInput<'a> {
    sender_root: &'a std::path::Path,
    receiver_root: &'a std::path::Path,
    receiver_ticket: &'a crate::daemon_core::ControlLiveTicket,
    sender_endpoint_id: &'a str,
    sender_node_id: &'a str,
    receiver_node_id: &'a str,
    topic: &'a str,
    policy_refs: &'a [String],
}

pub(super) struct LiveDirectionEvidence {
    pub(super) peer_bootstrap_refs: Vec<String>,
    pub(super) authority_refs: Vec<String>,
}

pub(super) struct TwoNodeRoots {
    pub(super) requester_store: std::path::PathBuf,
    pub(super) peer_store: std::path::PathBuf,
    pub(super) requester_node: std::path::PathBuf,
    pub(super) peer_node: std::path::PathBuf,
}

pub(super) struct TwoNodeLive {
    pub(super) roots: TwoNodeRoots,
    pub(super) topic: &'static str,
    pub(super) peer_live: LiveNodeHarness,
    pub(super) requester_live: LiveNodeHarness,
    pub(super) control_policy_refs: Vec<String>,
    pub(super) control_resource_refs: Vec<String>,
    pub(super) request_evidence: LiveDirectionEvidence,
    pub(super) response_evidence: LiveDirectionEvidence,
}

impl TwoNodeLive {
    pub(super) async fn shutdown(self) {
        self.peer_live.router.shutdown().await.expect("peer router shutdown");
        self.requester_live.router.shutdown().await.expect("requester router shutdown");
    }
}

fn two_node_roots() -> TwoNodeRoots {
    let roots = TwoNodeRoots {
        requester_store: temp_dir("retention-remote-clearance-live-two-node-requester-store"),
        peer_store: temp_dir("retention-remote-clearance-live-two-node-peer-store"),
        requester_node: temp_dir("retention-remote-clearance-live-two-node-requester-node"),
        peer_node: temp_dir("retention-remote-clearance-live-two-node-peer-node"),
    };
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &roots.requester_node,
        node_id: "requester-node",
    })
    .expect("init requester node");
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &roots.peer_node,
        node_id: "peer-node",
    })
    .expect("init peer node");
    crate::daemon_core::run_local_fixture_for_tests(&crate::daemon_core::RunInput {
        state_root: &roots.requester_node,
    })
    .expect("run requester node");
    crate::daemon_core::run_local_fixture_for_tests(&crate::daemon_core::RunInput {
        state_root: &roots.peer_node,
    })
    .expect("run peer node");
    assert!(roots.requester_node.exists());
    assert!(roots.peer_node.exists());
    roots
}

pub(super) async fn two_node_live() -> TwoNodeLive {
    let roots = two_node_roots();
    let topic = crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC;
    let peer_live = start_bound_live_node(&roots.peer_node, topic).await;
    let requester_live = start_bound_live_node(&roots.requester_node, topic).await;
    let control_policy_refs = vec![fake_ref("two-node-control-policy")];
    let control_resource_refs = vec![fake_ref("two-node-control-resource")];
    let request_evidence = install_live_direction_evidence(&LiveDirectionEvidenceInput {
        sender_root: &roots.requester_node,
        receiver_root: &roots.peer_node,
        receiver_ticket: &peer_live.ticket,
        sender_endpoint_id: &requester_live.ticket.live_endpoint_id,
        sender_node_id: "requester-node",
        receiver_node_id: "peer-node",
        topic,
        policy_refs: &control_policy_refs,
    });
    let response_evidence = install_live_direction_evidence(&LiveDirectionEvidenceInput {
        sender_root: &roots.peer_node,
        receiver_root: &roots.requester_node,
        receiver_ticket: &requester_live.ticket,
        sender_endpoint_id: &peer_live.ticket.live_endpoint_id,
        sender_node_id: "peer-node",
        receiver_node_id: "requester-node",
        topic,
        policy_refs: &control_policy_refs,
    });
    assert_ne!(peer_live.ticket.live_endpoint_id, requester_live.ticket.live_endpoint_id);
    assert!(!request_evidence.authority_refs.is_empty());
    TwoNodeLive {
        roots,
        topic,
        peer_live,
        requester_live,
        control_policy_refs,
        control_resource_refs,
        request_evidence,
        response_evidence,
    }
}

async fn start_bound_live_node(state_root: &std::path::Path, topic: &str) -> LiveNodeHarness {
    let identity_text = std::fs::read_to_string(state_root.join("identity.preserves")).expect("node identity file");
    let identity_value = crate::codec::parse_text(&identity_text).expect("parse node identity file");
    let identity = crate::credential::parse_identity(&identity_value).expect("parse node identity");
    let node_state = crate::node_state::DirectoryRoot::open(state_root).expect("open node state root");
    let identity_namespace = node_state.identity().expect("identity namespace");
    let transport_secret = crate::fabric_crypto_identity::load_transport_secret_for(
        &identity_namespace,
        crate::fabric_crypto_identity::TransportSecretLookup {
            expected_endpoint_id: &identity.endpoint_id,
            expected_handle_ref: &identity.secret_ref,
            backend_ref: &identity.backend_ref,
        },
    )
    .expect("load admitted transport secret");
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .address_lookup(lookup.clone())
        .alpns(vec![iroh_gossip::ALPN.to_vec()])
        .clear_ip_transports()
        .bind_addr((std::net::Ipv4Addr::LOCALHOST, 0))
        .expect("live endpoint bind addr")
        .secret_key(transport_secret)
        .bind()
        .await
        .expect("live endpoint bind");
    let endpoint_addr = endpoint.addr();
    let live_endpoint_id = format!("iroh:{}", endpoint.id());
    let address_refs = endpoint_addr.addrs.iter().map(ToString::to_string).collect::<Vec<_>>();
    let ticket_value = crate::daemon_core::control_live_ticket_value(&crate::daemon_core::ControlLiveTicketInput {
        node_id: &identity.node_id,
        identity_ref: &identity.identity_ref,
        logical_endpoint_id: &identity.endpoint_id,
        live_endpoint_id: &live_endpoint_id,
        topic,
        address_refs: &address_refs,
        policy_refs: &identity.policy_refs,
        evidence_refs: &identity.receipt_refs,
    })
    .expect("bound live ticket value");
    let ticket = crate::daemon_core::parse_control_live_ticket(&ticket_value).expect("bound live ticket");
    assert!(!address_refs.is_empty());
    assert_eq!(ticket.node_id, identity.node_id);
    lookup.add_endpoint_info(endpoint_addr);
    let gossip = iroh_gossip::Gossip::builder().spawn(endpoint.clone());
    let router = iroh::protocol::Router::builder(endpoint).accept(iroh_gossip::ALPN, gossip.clone()).spawn();
    let topic = gossip.subscribe(local_live_topic_id(topic), Vec::new()).await.expect("subscribe live topic");
    LiveNodeHarness { ticket, topic, router }
}

fn install_live_direction_evidence(input: &LiveDirectionEvidenceInput<'_>) -> LiveDirectionEvidence {
    let admission = crate::daemon_core::admit_control_live_peer(&crate::daemon_core::ControlLivePeerAdmitInput {
        state_root: input.receiver_root,
        ticket_value: &input.receiver_ticket.value,
        peer_id: input.sender_node_id,
        peer_endpoint_id: Some(input.sender_endpoint_id),
        sequence: 1,
        expires_at: None,
        policy_refs: input.policy_refs,
        evidence_refs: &[],
    })
    .expect("live peer admission");
    let import = crate::daemon_core::import_control_live_ticket(&crate::daemon_core::ControlLiveTicketImportInput {
        state_root: input.sender_root,
        ticket_value: &input.receiver_ticket.value,
        peer_admission_value: Some(&admission.value),
        expected_node: Some(input.receiver_node_id),
        expected_topic: Some(input.topic),
        expected_endpoint: Some(&input.receiver_ticket.live_endpoint_id),
        expected_peer: Some(input.sender_node_id),
        as_of_sequence: 1,
    })
    .expect("sender imports live ticket admission");
    assert_eq!(import.decision, "pass");
    let operations = vec!["gate".to_string()];
    let grant_value =
        crate::daemon_core::control_authority_grant_value(&crate::daemon_core::ControlAuthorityGrantInput {
            peer_id: input.sender_node_id,
            node_id: input.receiver_node_id,
            operations: &operations,
            target_scope: "*",
            resource_scope: "*",
            epoch: 1,
            expires_at: None,
            policy_refs: input.policy_refs,
            revocation_refs: &[],
            evidence_refs: &[],
        })
        .expect("live authority grant value");
    let sender_grant = crate::daemon_core::import_control_authority_grant(input.sender_root, &grant_value)
        .expect("sender imports authority grant");
    let receiver_grant = crate::daemon_core::import_control_authority_grant(input.receiver_root, &grant_value)
        .expect("receiver imports authority grant");
    assert_eq!(sender_grant.grant_ref, receiver_grant.grant_ref);
    LiveDirectionEvidence {
        peer_bootstrap_refs: vec![admission.admission_ref],
        authority_refs: vec![sender_grant.grant_ref],
    }
}

pub(super) struct ReceiverNode<'a>(pub(super) &'a str);

pub(super) async fn receive_one_live_ingress(
    state_root: &std::path::Path,
    topic: &str,
    receiver_node: ReceiverNode<'_>,
    receiver: &mut iroh_gossip::api::GossipTopic,
) -> crate::daemon_core::ControlLiveIngressReceive {
    assert!(!topic.is_empty());
    assert!(!receiver_node.0.is_empty());
    for _ in 0..16 {
        let event = tokio::time::timeout(std::time::Duration::from_millis(1_000), receiver.next())
            .await
            .expect("live receive event timeout")
            .expect("live receive stream ended")
            .expect("live receive event");
        if let Some(received) = crate::daemon_core::receive_control_live_ingress_event(
            state_root,
            &event,
            crate::daemon_core::LiveIngressTarget {
                topic,
                receiver_node: receiver_node.0,
            },
        )
        .expect("receive live ingress")
        {
            return received;
        }
    }
    panic!("live receiver did not observe ingress envelope");
}

fn local_live_topic_id(topic: &str) -> iroh_gossip::TopicId {
    let digest = blake3::hash(format!("molten.node-control.live.topic.v1:{topic}").as_bytes());
    iroh_gossip::TopicId::from_bytes(*digest.as_bytes())
}
