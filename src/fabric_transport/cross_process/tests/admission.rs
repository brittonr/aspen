use super::*;

pub(super) const STOPPED_PEER_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(300);
/// Scheduling slack on a loaded host, well under the ~3 s Iroh close drain it rules out.
pub(super) const RELEASE_SLACK: std::time::Duration = std::time::Duration::from_secs(1);
/// How long a test holds a client address before letting the client endpoint bind it.
pub(super) const HELD_ADDRESS: std::time::Duration = std::time::Duration::from_millis(100);
pub(super) const LIVE_SECRET_BYTE: u8 = 21;

pub(super) fn live_timeout() -> std::time::Duration {
    std::time::Duration::from_secs(TEST_TIMEOUT_SECONDS)
}

/// A claimed loopback address for the client endpoint to bind as its fixed address. Hold the claim
/// until the test ends, so no other socket takes the address before the endpoint binds it.
pub(super) fn fixed_client_addr() -> (std::net::SocketAddr, crate::test_loopback::PortClaims) {
    crate::test_loopback::claim_address(std::net::Ipv4Addr::LOCALHOST).expect("claimed client address")
}

pub(super) fn client_input_from(endpoint: Endpoint, bind_addr: std::net::SocketAddr) -> ClientInput {
    let mut input = client_input(endpoint);
    input.bind_addr = bind_addr;
    input
}

/// The endpoint of a listener that has already stopped.
pub(super) async fn stopped_peer() -> Endpoint {
    let stopped = listener().await;
    let endpoint = stopped.handoff().clone();
    drop(stopped);
    endpoint
}

pub(super) async fn exchange_with_live(client: &ClientEndpoint, live: &mut Listener) -> FrameEvidence {
    let input = client_input_from(live.handoff().clone(), client.bind_addr());
    let (sent, received) = tokio::join!(
        client.exchange_frame(input, PAYLOAD, live_timeout()),
        live.accept_one_frame(SESSION_REF, REQUEST_REF, live_timeout())
    );
    assert_eq!(received.expect("live peer receives").payload, PAYLOAD);
    sent.expect("live exchange from the fixed client address")
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn an_exchange_to_a_stopped_peer_returns_within_its_timeout_and_the_next_one_shot_rebinds_its_address()
{
    let stopped = stopped_peer().await;
    let mut live = listener_with_secret(LIVE_SECRET_BYTE).await;
    let (fixed, _claim) = fixed_client_addr();
    let started = tokio::time::Instant::now();
    let error = exchange_frame(client_input_from(stopped, fixed), PAYLOAD, STOPPED_PEER_TIMEOUT)
        .await
        .expect_err("stopped peer");
    let elapsed = started.elapsed();
    assert!(elapsed < STOPPED_PEER_TIMEOUT + RELEASE_SLACK, "the caller waited {elapsed:?}");
    assert!(error.to_string().contains("cross-process connect timed out"), "{error}");

    // A one-shot exchange right after it binds the same fixed address once the aborted endpoint lets
    // go.
    let input = client_input_from(live.handoff().clone(), fixed);
    let (client, server) = tokio::join!(
        exchange_frame(input, PAYLOAD, live_timeout()),
        live.accept_one_frame(SESSION_REF, REQUEST_REF, live_timeout())
    );
    client.expect("live exchange from the rebound address");
    assert_eq!(server.expect("live peer receives").payload, PAYLOAD);
}

/// Like the voters of one Raft step: the first dial reaches a stopped peer, the next one a live
/// peer, from the same persistent endpoint with no other await in between.
// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_persistent_client_endpoint_dials_a_live_peer_right_after_a_stopped_one() {
    let stopped = stopped_peer().await;
    let mut live = listener_with_secret(LIVE_SECRET_BYTE).await;
    let (fixed, _claim) = fixed_client_addr();
    let client = ClientEndpoint::new(fixed, client_input(stopped.clone()).capability).expect("client endpoint");
    let started = tokio::time::Instant::now();
    let error = client
        .exchange_frame(client_input_from(stopped, client.bind_addr()), PAYLOAD, STOPPED_PEER_TIMEOUT)
        .await
        .expect_err("stopped peer");
    let elapsed = started.elapsed();
    assert!(elapsed < STOPPED_PEER_TIMEOUT + RELEASE_SLACK, "the caller waited {elapsed:?}");
    assert!(error.to_string().contains("cross-process connect timed out"), "{error}");

    let first = exchange_with_live(&client, &mut live).await;
    let second = exchange_with_live(&client, &mut live).await;
    assert_eq!(first.delivery, DeliveryOutcome::Delivered);
    assert_eq!(second.delivery, DeliveryOutcome::Delivered);
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_closed_client_endpoint_is_rebuilt_on_its_fixed_address() {
    let mut live = listener().await;
    let (fixed, _claim) = fixed_client_addr();
    let client = ClientEndpoint::new(fixed, client_input(live.handoff().clone()).capability).expect("client endpoint");
    exchange_with_live(&client, &mut live).await;
    client.close_bound_endpoint().await;
    let rebuilt = exchange_with_live(&client, &mut live).await;
    assert_eq!(rebuilt.delivery, DeliveryOutcome::Delivered);
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_client_endpoint_retries_its_bind_until_the_address_is_released() {
    let mut live = listener().await;
    let (fixed, _claim) = fixed_client_addr();
    let held = std::net::UdpSocket::bind(fixed).expect("hold the client address");
    let release = tokio::spawn(async move {
        tokio::time::sleep(HELD_ADDRESS).await;
        drop(held);
    });
    let client = ClientEndpoint::new(fixed, client_input(live.handoff().clone()).capability).expect("client");
    let evidence = exchange_with_live(&client, &mut live).await;
    assert_eq!(evidence.delivery, DeliveryOutcome::Delivered);
    release.await.expect("address released");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_client_endpoint_whose_address_stays_taken_fails_classified_within_its_timeout() {
    let live = listener().await;
    let (fixed, _claim) = fixed_client_addr();
    let _held = std::net::UdpSocket::bind(fixed).expect("hold the client address");
    let input = client_input_from(live.handoff().clone(), fixed);
    let client = ClientEndpoint::new(fixed, input.capability.clone()).expect("client");
    let started = tokio::time::Instant::now();
    let error = client.exchange_frame(input, PAYLOAD, STOPPED_PEER_TIMEOUT).await.expect_err("taken address");
    let elapsed = started.elapsed();
    assert!(elapsed < STOPPED_PEER_TIMEOUT + RELEASE_SLACK, "the caller waited {elapsed:?}");
    assert_eq!(error.class(), Some(crate::failures::FailureClass::TransportFailure), "{error}");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_client_endpoint_denies_an_input_bound_to_another_address_or_capability() {
    let live = listener().await;
    let (fixed, _claim) = fixed_client_addr();
    let input = client_input_from(live.handoff().clone(), fixed);
    let client = ClientEndpoint::new(input.bind_addr, input.capability.clone()).expect("client");
    let mut other_address = input.clone();
    let (other, _other_claim) = fixed_client_addr();
    other_address.bind_addr = other;
    let mut other_capability = input;
    other_capability.capability = peer_capability("node-a");
    for foreign in [other_address, other_capability] {
        let error = client.exchange_frame(foreign, PAYLOAD, STOPPED_PEER_TIMEOUT).await.expect_err("foreign input");
        assert!(error.to_string().contains("not bound to this client endpoint"), "{error}");
    }
}
