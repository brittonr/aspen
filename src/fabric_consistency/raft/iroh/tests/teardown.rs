//! Teardown with a peer mid-exchange: cancelling ingress drops a poll whose accepted session is
//! still counted. Shutdown retires exactly that in-flight session so the listener drains; any other
//! counted session stays counted and drain still refuses it.

use super::*;

const COUNTED_POLL: std::time::Duration = std::time::Duration::from_millis(10);

fn test_timeout() -> std::time::Duration {
    std::time::Duration::from_secs(crate::fabric_transport::cross_process::tests::TEST_TIMEOUT_SECONDS)
}

fn ingress_config(session: &str) -> ReplicaIngressConfig {
    ReplicaIngressConfig {
        session_ref: super::tests::test_ref(session),
        accept_timeout: test_timeout(),
        event_capacity: INGRESS_TEST_CAPACITY,
        delivery_limit: INGRESS_TEST_DELIVERY_LIMIT,
        delivery_window: INGRESS_TEST_WINDOW,
    }
}

/// An admitted peer that completes its handshake and never opens a stream, like a peer guest that
/// was killed or exited without closing. The listener accepts only while it is polled.
async fn stalled_peer(
    handoff: &crate::fabric_transport::Endpoint,
    peer_id: &str,
) -> (::iroh::Endpoint, ::iroh::endpoint::Connection) {
    let input = crate::fabric_transport::cross_process::tests::client_input_for(handoff.clone(), peer_id);
    let alpn = input.protocol.alpn.as_bytes().to_vec();
    crate::fabric_transport::cross_process::connect_without_exchange(input, &alpn, test_timeout())
        .await
        .expect("admitted peer completes its handshake")
}

/// Wait, within the test timeout, until a poll has counted `accepted` sessions.
async fn wait_until_accepted(probe: &std::sync::atomic::AtomicU64, accepted: u64) {
    let counted = async {
        while probe.load(std::sync::atomic::Ordering::Acquire) < accepted {
            tokio::time::sleep(COUNTED_POLL).await;
        }
    };
    tokio::time::timeout(test_timeout(), counted)
        .await
        .unwrap_or_else(|_| panic!("no poll counted session {accepted} within the test timeout"));
    assert_eq!(probe.load(std::sync::atomic::Ordering::Acquire), accepted);
}

// r[verify molten.fabric_transport.cross_process_listener]
#[tokio::test]
async fn ingress_shutdown_mid_session_retires_the_cancelled_session_so_drain_succeeds() {
    let listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let handoff = listener.handoff().clone();
    let accepted = listener.accepted_sessions_probe();
    let pump = ReplicaIngressPump::spawn(listener, ingress_config("ingress-teardown-session")).expect("ingress pump");
    let (peer, connection) = stalled_peer(&handoff, NODE_B).await;
    // The pump's poll counted the stalled session and sits inside it when ingress shuts down.
    wait_until_accepted(&accepted, 1).await;

    let (listener, abandoned) = pump.shutdown_counting_abandoned().await;
    let listener = listener.expect("ingress shutdown returns the listener");
    assert_eq!(abandoned, 1, "shutdown retires and counts the cancelled session");
    assert_eq!(listener.state().accepted_sessions, 1);
    assert_eq!(listener.state().active_sessions, 0, "the cancelled session must not stay counted");
    listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect("listener drains after a cancelled mid-session poll");
    drop(connection);
    peer.close().await;
}

// r[verify molten.fabric_transport.cross_process_listener]
#[tokio::test]
async fn a_counted_session_that_is_not_the_cancelled_poll_still_makes_drain_refuse() {
    let mut listener = crate::fabric_transport::cross_process::tests::listener().await.expect("cross-process listener");
    let handoff = listener.handoff().clone();
    let accepted = listener.accepted_sessions_probe();
    let session_ref = super::tests::test_ref("ingress-leaked-session");
    // A poll dropped mid-session without a retire leaves a leaked count, as an Ok path that skipped
    // its session terminal would. Shutdown of a later pump must not retire it.
    let (leaked_peer, leaked_connection) = {
        let poll = std::pin::pin!(listener.poll_one_derived_frame(
            &session_ref,
            test_timeout(),
            |_peer_id: &str, _payload: &[u8]| -> crate::failures::Result<String> {
                Err(crate::failures::Failure::invalid_harness("a stalled peer sends no frame"))
            },
        ));
        let counted = async {
            let peer = stalled_peer(&handoff, NODE_B).await;
            wait_until_accepted(&accepted, 1).await;
            peer
        };
        tokio::select! {
            _ = poll => panic!("the stalled peer's poll must not complete"),
            peer = counted => peer,
        }
    };
    let pump = ReplicaIngressPump::spawn(listener, ingress_config("ingress-leak-session")).expect("ingress pump");
    let (peer, connection) = stalled_peer(&handoff, super::super::tests::NODE_C).await;
    wait_until_accepted(&accepted, 2).await;

    let (listener, abandoned) = pump.shutdown_counting_abandoned().await;
    let listener = listener.expect("ingress shutdown returns the listener");
    assert_eq!(abandoned, 1, "shutdown retires only the session its own cancelled poll counted");
    assert_eq!(listener.state().active_sessions, 1, "the leaked session stays counted");
    let refused = listener
        .drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest)
        .await
        .expect_err("drain refuses while a leaked session is counted");
    assert!(refused.to_string().contains("requires all sessions to be terminal"), "{refused}");
    drop((connection, leaked_connection));
    peer.close().await;
    leaked_peer.close().await;
}
