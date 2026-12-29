use super::*;

const VOTER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
/// Scheduling slack on a loaded host, well under the ~3 s Iroh close drain it rules out.
const SEND_SLACK: std::time::Duration = std::time::Duration::from_secs(1);
const STOPPED_SECRET_BYTE: u8 = 31;
const LIVE_SECRET_BYTE: u8 = 32;

/// A claimed loopback address for the transport to bind as its fixed client address. Hold the claim
/// until the test ends, so no other socket takes the address before the transport binds it.
fn fixed_client_addr() -> (std::net::SocketAddr, crate::test_loopback::PortClaims) {
    crate::test_loopback::claim_address(std::net::Ipv4Addr::LOCALHOST).expect("claimed client address")
}

/// Node A's admitted client towards `endpoint`, dialing from `bind_addr`.
fn node_a_input(
    endpoint: crate::fabric_transport::Endpoint,
    bind_addr: std::net::SocketAddr,
) -> crate::fabric_transport::ClientInput {
    let mut input =
        crate::fabric_transport::cross_process::tests::client_input_for(endpoint, super::super::tests::NODE_A);
    input.bind_addr = bind_addr;
    input
}

/// The voters of one Raft step, in peer order: the stopped voter sorts first, so its failed send
/// comes right before the live voter's send from the same fixed client address.
// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn a_send_to_a_stopped_voter_leaves_the_fixed_client_endpoint_to_the_next_voter() {
    let group = super::super::tests::active_group();
    let state = super::super::tests::started_state(&group, super::super::tests::NODE_A);
    let election = apply_replica_event(&state, ReplicaEvent::ElectionTimeout {
        timer_ref: state.active_election_timer_ref.clone(),
    })
    .expect("election");
    let to_stopped = super::super::tests::sent_envelope_to(&election, NODE_B);
    let to_live = super::super::tests::sent_envelope_to(&election, super::super::tests::NODE_C);
    let stopped = crate::fabric_transport::cross_process::tests::listener_with_secret(STOPPED_SECRET_BYTE)
        .await
        .expect("stopped listener");
    let stopped_endpoint = stopped.handoff().clone();
    drop(stopped);
    let mut live = crate::fabric_transport::cross_process::tests::listener_with_secret(LIVE_SECRET_BYTE)
        .await
        .expect("live listener");
    let (fixed, _claim) = fixed_client_addr();
    let live_input = node_a_input(live.handoff().clone(), fixed);
    let session_ref = live_input.session_ref.clone();
    let peers = [
        (NODE_B.to_owned(), node_a_input(stopped_endpoint, fixed)),
        (super::super::tests::NODE_C.to_owned(), live_input),
    ];
    let mut transport =
        ReplicaTransportPort::new(super::super::tests::test_ref("fixed-egress"), peers.into(), VOTER_TIMEOUT)
            .expect("transport");

    let started = tokio::time::Instant::now();
    let refused = transport.send(&to_stopped).await;
    let elapsed = started.elapsed();
    assert!(refused.is_err(), "a stopped voter never acknowledges");
    assert!(elapsed < VOTER_TIMEOUT + SEND_SLACK, "the step waited {elapsed:?}");

    let (sent, received) =
        tokio::join!(transport.send(&to_live), receive_replica_event(&mut live, &session_ref, VOTER_TIMEOUT));
    let received = received.expect("the live voter receives the vote request");
    assert_eq!(sent.expect("acknowledged vote request"), received.transport_evidence.acknowledgement_ref);
    assert_eq!(received.event, ReplicaEvent::Message { envelope: to_live });
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
async fn a_transport_whose_peers_dial_from_different_client_addresses_is_denied() {
    let listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let ((to_b, _b_claim), (to_c, _c_claim)) = (fixed_client_addr(), fixed_client_addr());
    let peers = [
        (NODE_B.to_owned(), node_a_input(listener.handoff().clone(), to_b)),
        (super::super::tests::NODE_C.to_owned(), node_a_input(listener.handoff().clone(), to_c)),
    ];
    let error = ReplicaTransportPort::new(super::super::tests::test_ref("split-egress"), peers.into(), VOTER_TIMEOUT)
        .expect_err("one transport has one client endpoint");
    assert!(error.to_string().contains("share one client bind address"), "{error}");
}
