//! Teardown with a peer mid-exchange: cancelling ingress drops a poll whose accepted session is
//! still counted, and the returned listener must still drain.

use super::*;

const MID_SESSION_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

async fn connected_peer(
    handoff: &crate::fabric_transport::Endpoint,
) -> (::iroh::Endpoint, ::iroh::endpoint::Connection) {
    let descriptor = &handoff.descriptor;
    let identity = descriptor.public_endpoint_identity.strip_prefix("iroh:").expect("iroh identity");
    let address = descriptor.locators[0].value.strip_prefix("ip:").expect("ip locator");
    let target = ::iroh::EndpointAddr::from_parts(identity.parse::<::iroh::EndpointId>().expect("endpoint id"), [
        ::iroh::TransportAddr::Ip(crate::fabric_transport::parse_ip_hint(address).expect("listener address")),
    ]);
    let secret = crate::fabric_transport::cross_process::tests::peer_secret(NODE_B);
    let endpoint = ::iroh::Endpoint::builder(::iroh::endpoint::presets::Minimal)
        .relay_mode(::iroh::RelayMode::Disabled)
        .portmapper_config(::iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
        .expect("peer bind address")
        .secret_key(::iroh::SecretKey::from_bytes(&secret))
        .bind()
        .await
        .expect("peer endpoint");
    // The listener accepts only while ingress polls it, so connect after the pump has started.
    let connection = endpoint
        .connect(target, descriptor.alpn.as_bytes())
        .await
        .unwrap_or_else(|error| panic!("admitted peer connection: {error}"));
    (endpoint, connection)
}

// r[verify molten.fabric_transport.cross_process_listener]
#[tokio::test]
async fn ingress_shutdown_mid_session_retires_the_abandoned_session_so_drain_succeeds() {
    let listener = crate::fabric_transport::cross_process::tests::listener().await;
    let handoff = listener.handoff().clone();
    let pump = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: super::tests::test_ref("ingress-teardown-session"),
        accept_timeout: std::time::Duration::from_secs(
            crate::fabric_transport::cross_process::tests::TEST_TIMEOUT_SECONDS,
        ),
        event_capacity: INGRESS_TEST_CAPACITY,
        delivery_limit: INGRESS_TEST_DELIVERY_LIMIT,
        delivery_window: INGRESS_TEST_WINDOW,
    })
    .expect("ingress pump");
    let (peer, connection) = connected_peer(&handoff).await;
    // The admitted peer connects and never opens a stream, like a peer guest that was killed or
    // exited without closing: the listener's poll sits inside its counted session when ingress
    // shuts down at the end of the run.
    tokio::time::sleep(MID_SESSION_WAIT).await;
    let listener = pump.shutdown().await.expect("ingress shutdown returns the listener");
    assert_eq!(listener.state().active_sessions, 0, "the cancelled session must not stay counted");
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("listener drains after a cancelled mid-session poll");
    drop(connection);
    peer.close().await;
}
