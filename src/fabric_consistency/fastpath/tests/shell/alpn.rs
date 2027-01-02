//! Plan risk (11) and the ALPN contract: fast-path frames ride their own Iroh ALPN with the Raft
//! protocol's framing and limits, and reuse its admitted-peer authentication and ingress budget.
//! These tests bind real loopback Iroh endpoints with the cross-process test peers, whose keys and
//! admissions the Raft transport's own authentication tests use.

mod budget;
mod receive;

type Pump = crate::fabric_consistency::raft::ReplicaIngressPump<crate::fabric_consistency::raft::FastPathFrameSource>;
type Port = crate::fabric_consistency::raft::FastPathTransportPort;
type Source = crate::fabric_consistency::raft::FastPathFrameSource;
type SenderOf = crate::fabric_consistency::raft::FastPathSenderOf;
type Input = crate::fabric_transport::ClientInput;
type Endpoint = crate::fabric_transport::Endpoint;

const NODE_A: &str = "node-a";
const NODE_B: &str = "node-b";
const NODE_C: &str = "node-c";
const LISTENER_SECRET_BYTE: u8 = 41;
const INGRESS_CAPACITY: usize = 4;
const DELIVERY_LIMIT: u64 = 4;
const DELIVERY_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

fn timeout() -> std::time::Duration {
    std::time::Duration::from_secs(crate::fabric_transport::cross_process::tests::TEST_TIMEOUT_SECONDS)
}

fn loopback() -> std::net::SocketAddr {
    std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0))
}

fn listener_capability() -> crate::fabric_transport::EndpointCapability {
    crate::fabric_transport::EndpointCapability::from_secret_bytes(
        [LISTENER_SECRET_BYTE; crate::fabric_transport::IROH_SECRET_KEY_BYTES],
        super::test_ref("fast-path-listener-capability"),
    )
    .expect("listener capability")
}

/// A client input on the shared test profile and Raft-side protocol, dialing an unbound endpoint.
fn raft_input() -> Input {
    let identity = listener_capability().public_endpoint_identity();
    let address = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 49_152));
    let endpoint =
        crate::fabric_transport::cross_process::tests::derived_endpoint(&identity, address).expect("Raft endpoint");
    crate::fabric_transport::cross_process::tests::client_input_for(endpoint, NODE_A)
}

/// A listener bound with the fast-path protocol, admitting exactly `admitted` test peers.
async fn fast_listener(admitted: &[&str]) -> crate::fabric_transport::Listener {
    let template = raft_input();
    let descriptor = &template.endpoint.descriptor;
    debug_assert!(!descriptor.listener_identity_ref.is_empty());
    debug_assert!(!template.protocol.protocol_id.is_empty());
    crate::fabric_transport::Listener::bind(crate::fabric_transport::ListenerInput {
        profile: template.profile.clone(),
        protocol: crate::fabric_consistency::raft::fast_path_protocol(&template.protocol),
        capability: listener_capability(),
        bind_addr: loopback(),
        listener_identity_ref: descriptor.listener_identity_ref.clone(),
        expected_peer_context_ref: descriptor.expected_peer_context_ref.clone(),
        locator_cohort_ref: descriptor.locator_cohort_ref.clone(),
        disclosure: descriptor.disclosure.clone(),
        validity: descriptor.validity.clone(),
        admission: crate::fabric_transport::EndpointAdmissionState::fully_active(),
        observed_tick: template.expected.observed_tick,
        admitted_peers: crate::fabric_transport::cross_process::tests::admitted_test_peers(admitted),
    })
    .await
    .expect("fast-path listener")
}

/// A client input dialing `endpoint` on the fast-path protocol, authenticated as test peer `peer`.
fn fast_input(endpoint: Endpoint, peer: &str) -> Input {
    let mut input = crate::fabric_transport::cross_process::tests::client_input_for(endpoint, peer);
    input.protocol = crate::fabric_consistency::raft::fast_path_protocol(&input.protocol);
    input
}

fn port_with(input: Input) -> crate::failures::Result<Port> {
    Port::new([(NODE_B.to_owned(), input)].into(), timeout())
}

/// A transport whose peer `node-b` is the listener at `endpoint`, dialing as test peer `peer`.
fn port(endpoint: Endpoint, peer: &str) -> Port {
    port_with(fast_input(endpoint, peer)).expect("fast-path transport")
}

/// Fast-path ingress over a listener admitting `admitted`, naming senders with `sender_of`.
async fn ingress(admitted: &[&str], sender_of: SenderOf) -> (Pump, Endpoint) {
    let listener = fast_listener(admitted).await;
    let endpoint = listener.handoff().clone();
    let source = Source::new(listener, sender_of).expect("fast-path frame source");
    let session_ref = fast_input(endpoint.clone(), NODE_A).session_ref;
    let pump = Pump::spawn_source(source, crate::fabric_consistency::raft::ReplicaIngressConfig {
        session_ref,
        accept_timeout: timeout(),
        event_cap: INGRESS_CAPACITY,
        delivery_cap: DELIVERY_LIMIT,
        delivery_window: DELIVERY_WINDOW,
    })
    .expect("fast-path ingress pump");
    (pump, endpoint)
}

fn fast_frame(from: &str, view: u64) -> crate::fabric_consistency::fastpath::shell::FastPathFrame {
    crate::fabric_consistency::fastpath::shell::FastPathFrame {
        group_binding_ref: super::test_ref("group-binding"),
        from: from.to_owned(),
        to: NODE_B.to_owned(),
        term: 1,
        fencing_epoch: 1,
        config_epoch: 1,
        message: crate::fabric_consistency::fastpath::shell::FastPathMessage::Install { view },
    }
}

fn frame_bytes(from: &str) -> Vec<u8> {
    crate::fabric_consistency::fastpath::shell::encode_frame(&fast_frame(from, 1)).expect("fast-path frame bytes")
}

/// `node-a`'s frame is delivered, with the acknowledged evidence, to its admitted peer id.
async fn deliver_as_node_a(pump: &mut Pump, endpoint: Endpoint) {
    let payload = frame_bytes(NODE_A);
    let transport = port(endpoint, NODE_A);
    let (sent, received) = tokio::join!(transport.send(NODE_B, &payload), pump.next());
    let received = received.expect("the authenticated sender's frame is delivered");
    assert_eq!(sent.expect("acknowledged frame"), received.transport_evidence.acknowledgement_ref);
    assert_eq!(received.peer_id, NODE_A);
    assert_eq!(received.payload, payload);
}

async fn close(mut pump: Pump) {
    assert!(pump.try_next().is_none(), "no other frame was delivered");
    let listener = pump.shutdown().await.expect("ingress survived every rejected connection").into_listener();
    assert_eq!(listener.state().active_sessions, 0);
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("listener cleanup");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[test]
fn fast_protocol_keeps_the_raft_framing_and_limits_under_its_own_id() {
    let raft = raft_input().protocol;
    let fast = crate::fabric_consistency::raft::fast_path_protocol(&raft);
    assert_ne!(raft.alpn, crate::fabric_consistency::raft::FAST_PATH_ALPN);
    assert_eq!(fast.alpn, crate::fabric_consistency::raft::FAST_PATH_ALPN);
    assert_eq!(fast.protocol_id, "consensus-fastpath");
    assert_ne!(fast.protocol_id, raft.protocol_id);
    let mut restored = fast;
    restored.protocol_id.clone_from(&raft.protocol_id);
    restored.alpn.clone_from(&raft.alpn);
    assert_eq!(restored, raft, "framing, limits, and registration are the Raft protocol's");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
async fn ports_refuse_the_raft_protocol_and_accept_their_own() {
    let listener = fast_listener(&[NODE_A]).await;
    let endpoint = listener.handoff().clone();
    assert!(port_with(fast_input(endpoint.clone(), NODE_A)).is_ok(), "the fast-path input is accepted");
    let raft_protocol = crate::fabric_transport::cross_process::tests::client_input_for(endpoint, NODE_A);
    let error = port_with(raft_protocol).expect_err("a Raft-protocol input is refused");
    assert!(error.to_string().contains("fast-path ALPN"), "{error}");
    let raft_endpoint = fast_input(raft_input().endpoint, NODE_A);
    let error = port_with(raft_endpoint).expect_err("an input expecting a Raft endpoint is refused");
    assert!(error.to_string().contains("fast-path ALPN"), "{error}");

    let source = Source::new(listener, crate::fabric_consistency::fastpath::shell::frame_sender)
        .expect("the fast-path listener is accepted");
    let raft_listener =
        crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let Err(error) = Source::new(raft_listener, crate::fabric_consistency::fastpath::shell::frame_sender) else {
        panic!("a Raft listener is refused as a fast-path frame source");
    };
    assert!(error.to_string().contains("fast-path ALPN"), "{error}");
    source
        .into_listener()
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("listener cleanup");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
async fn spoofed_fast_path_sender_is_dropped_as_unauthenticated_and_the_admitted_sender_is_delivered() {
    let (mut pump, endpoint) =
        ingress(&[NODE_A, NODE_C], crate::fabric_consistency::fastpath::shell::frame_sender).await;
    // Node C is admitted, but it authenticates as node C while its frame names node A.
    let spoofed = port(endpoint.clone(), NODE_C).send(NODE_B, &frame_bytes(NODE_A)).await;
    assert!(spoofed.is_err(), "a peer speaking for another peer is never acknowledged");
    deliver_as_node_a(&mut pump, endpoint).await;
    assert_eq!(pump.dropped_frames(), 1);
    assert_eq!(pump.authentication_failures(), 1);
    close(pump).await;
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
async fn unadmitted_fast_path_endpoint_is_dropped_as_unauthenticated_and_ingress_continues() {
    let (mut pump, endpoint) = ingress(&[NODE_A], crate::fabric_consistency::fastpath::shell::frame_sender).await;
    // Node C holds a valid key and the exact descriptor, but this listener does not admit it.
    let refused = port(endpoint.clone(), NODE_C).send(NODE_B, &frame_bytes(NODE_C)).await;
    assert!(refused.is_err(), "an unadmitted endpoint obtains no delivered-frame evidence");
    deliver_as_node_a(&mut pump, endpoint).await;
    assert_eq!(pump.dropped_frames(), 1);
    assert_eq!(pump.authentication_failures(), 1);
    close(pump).await;
}
