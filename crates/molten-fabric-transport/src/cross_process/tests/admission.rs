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

const EPHEMERAL_RANGE_PATH: &str = "/proc/sys/net/ipv4/ip_local_port_range";
const DEFAULT_EPHEMERAL_LOW: u16 = 32_768;
const DEFAULT_EPHEMERAL_HIGH: u16 = 60_999;
const CANDIDATE_PORT_FLOOR: u16 = 10_000;
const PROCESS_PORT_STRIDE: usize = 7_919;
const RESERVATION_PORT_LANE: usize = 64;

static PORT_RESERVATIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CLAIMED_PORTS: std::sync::LazyLock<std::sync::Mutex<std::collections::BTreeSet<u16>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::BTreeSet::new()));

pub(super) struct LoopbackPortClaim(u16);

impl Drop for LoopbackPortClaim {
    fn drop(&mut self) {
        if let Ok(mut claimed) = CLAIMED_PORTS.lock() {
            claimed.remove(&self.0);
        }
    }
}

fn ephemeral_port_range() -> std::ops::RangeInclusive<u16> {
    std::fs::read_to_string(EPHEMERAL_RANGE_PATH)
        .ok()
        .and_then(|text| {
            let mut parts = text.split_whitespace();
            let low = parts.next()?.parse::<u16>().ok()?;
            let high = parts.next()?.parse::<u16>().ok()?;
            (low <= high).then_some(low..=high)
        })
        .unwrap_or(DEFAULT_EPHEMERAL_LOW..=DEFAULT_EPHEMERAL_HIGH)
}

/// A claimed loopback address outside the kernel ephemeral port range for the client endpoint to
/// bind as its fixed address. Hold the claim until the test ends, so no other concurrent test takes
/// the address before the endpoint binds it.
pub(super) fn fixed_client_addr() -> (std::net::SocketAddr, LoopbackPortClaim) {
    let ephemeral = ephemeral_port_range();
    let candidates: Vec<u16> = (CANDIDATE_PORT_FLOOR..=u16::MAX).filter(|port| !ephemeral.contains(port)).collect();
    assert!(!candidates.is_empty(), "ephemeral range leaves no test port");
    let pid = usize::try_from(std::process::id()).unwrap_or_default();
    let reservation = PORT_RESERVATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid_stride_index = pid.wrapping_mul(PROCESS_PORT_STRIDE).checked_rem(candidates.len()).unwrap_or_default();
    let lane = reservation.wrapping_mul(RESERVATION_PORT_LANE).checked_rem(candidates.len()).unwrap_or_default();
    let start = pid_stride_index.wrapping_add(lane).checked_rem(candidates.len()).unwrap_or_default();
    let mut claimed = CLAIMED_PORTS.lock().expect("claimed ports lock");
    for port in candidates.as_slice().iter().cycle().skip(start).take(candidates.len()).copied() {
        if claimed.contains(&port) {
            continue;
        }
        let addr = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port));
        if std::net::TcpListener::bind(addr).is_ok() && std::net::UdpSocket::bind(addr).is_ok() {
            claimed.insert(port);
            debug_assert!(!ephemeral.contains(&port));
            return (addr, LoopbackPortClaim(port));
        }
    }
    panic!("no free loopback port outside the ephemeral range");
}

pub(super) fn client_input_from(endpoint: Endpoint, bind_addr: std::net::SocketAddr) -> ClientInput {
    let mut input = client_input(endpoint);
    input.bind_addr = bind_addr;
    input
}

/// The endpoint of a listener that has already stopped.
pub(super) async fn stopped_peer() -> molten_node_host::error::Result<Endpoint> {
    let stopped = listener().await?;
    let endpoint = stopped.handoff().clone();
    drop(stopped);
    Ok(endpoint)
}

pub(super) async fn exchange_with_live(client: &ClientEndpoint, live: &mut Listener) -> FrameEvidence {
    let input = client_input_from(live.handoff().clone(), client.bind_addr());
    let (sent, received) = tokio::join!(
        client.exchange_frame(input, PAYLOAD, live_timeout()),
        live.accept_one_frame(
            FrameExchangeRefs {
                session_ref: SESSION_REF,
                request_ref: REQUEST_REF
            },
            live_timeout()
        )
    );
    assert_eq!(received.expect("live peer receives").payload, PAYLOAD);
    sent.expect("live exchange from the fixed client address")
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn an_exchange_to_a_stopped_peer_returns_within_its_timeout_and_the_next_one_shot_rebinds_its_address()
{
    let stopped = stopped_peer().await.expect("stopped peer");
    let mut live = listener_with_secret(LIVE_SECRET_BYTE).await.expect("live listener");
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
        live.accept_one_frame(
            FrameExchangeRefs {
                session_ref: SESSION_REF,
                request_ref: REQUEST_REF
            },
            live_timeout()
        )
    );
    client.expect("live exchange from the rebound address");
    assert_eq!(server.expect("live peer receives").payload, PAYLOAD);
}

/// Like the voters of one Raft step: the first dial reaches a stopped peer, the next one a live
/// peer, from the same persistent endpoint with no other await in between.
// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_persistent_client_endpoint_dials_a_live_peer_right_after_a_stopped_one() {
    let stopped = stopped_peer().await.expect("stopped peer");
    let mut live = listener_with_secret(LIVE_SECRET_BYTE).await.expect("live listener");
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
    let mut live = listener().await.expect("live listener");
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
    let mut live = listener().await.expect("live listener");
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
    let live = listener().await.expect("live listener");
    let (fixed, _claim) = fixed_client_addr();
    let _held = std::net::UdpSocket::bind(fixed).expect("hold the client address");
    let input = client_input_from(live.handoff().clone(), fixed);
    let client = ClientEndpoint::new(fixed, input.capability.clone()).expect("client");
    let started = tokio::time::Instant::now();
    let error = client.exchange_frame(input, PAYLOAD, STOPPED_PEER_TIMEOUT).await.expect_err("taken address");
    let elapsed = started.elapsed();
    assert!(elapsed < STOPPED_PEER_TIMEOUT + RELEASE_SLACK, "the caller waited {elapsed:?}");
    assert_eq!(error.class(), Some(molten_node_host::error::FailureClass::TransportFailure), "{error}");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[tokio::test]
pub(super) async fn a_client_endpoint_denies_an_input_bound_to_another_address_or_capability() {
    let live = listener().await.expect("live listener");
    let (fixed, _claim) = fixed_client_addr();
    let input = client_input_from(live.handoff().clone(), fixed);
    let client = ClientEndpoint::new(input.bind_addr, input.capability.clone()).expect("client");
    let mut other_address = input.clone();
    let (other, _other_claim) = fixed_client_addr();
    other_address.bind_addr = other;
    let mut other_capability = input;
    other_capability.capability = super::helpers::peer_capability("node-a");
    for foreign in [other_address, other_capability] {
        let error = client.exchange_frame(foreign, PAYLOAD, STOPPED_PEER_TIMEOUT).await.expect_err("foreign input");
        assert!(error.to_string().contains("not bound to this client endpoint"), "{error}");
    }
}
