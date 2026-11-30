//! `IrohFastPath` decodes what ingress delivers and keeps a frame only when its decoded sender is
//! the authenticated peer. The listener's sender check normally refuses such payloads first; these
//! tests bind a sender decoder that names `node-a` for any bytes, so a payload that does not decode
//! or names another sender reaches the service's own check.

use crate::fabric_consistency::fastpath::shell::FastPathTransport;

type Fast = crate::fabric_consistency::fastpath::shell::IrohFastPath;
type Frame = crate::fabric_consistency::fastpath::shell::FastPathFrame;

const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(10);

/// Names `node-a` as the sender of any bytes, bypassing the wire decoder.
fn any_bytes_from_node_a(bytes: &[u8]) -> crate::error::Result<(String, String)> {
    Ok((super::NODE_A.to_owned(), crate::preserves_rail::content_ref_from_bytes(bytes)))
}

/// The service over a listener admitting `node-a`, sending to it as `node-a`.
async fn fast_path() -> (Fast, super::Endpoint) {
    let (pump, endpoint) = super::ingress(&[super::NODE_A], any_bytes_from_node_a).await;
    (Fast::new(super::port(endpoint.clone(), super::NODE_A), pump), endpoint)
}

/// The next delivered frame, or `None` once the service dropped one as undecodable.
async fn received(fast: &mut Fast) -> Option<Frame> {
    let undecodable = fast.undecodable();
    let wait = async {
        loop {
            if let Some(frame) = fast.receive_frame().expect("a live ingress receives") {
                return Some(frame);
            }
            if fast.undecodable() > undecodable {
                return None;
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    };
    tokio::time::timeout(super::timeout(), wait)
        .await
        .expect("the delivered frame is received or dropped")
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn iroh_fast_path_receives_its_authenticated_sender_frame_over_loopback() {
    let (mut fast, _endpoint) = fast_path().await;
    let sent = super::fast_frame(super::NODE_A, 1);
    fast.send_frame(&sent).await.expect("acknowledged fast-path frame");
    assert_eq!(received(&mut fast).await, Some(sent));
    assert_eq!(fast.undecodable(), 0);
    assert!(fast.receive_frame().expect("a live ingress receives").is_none(), "one send delivers one frame");
}

// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
// r[verify molten.fabric_consistency.live_service_ports]
#[tokio::test]
async fn iroh_fast_path_drops_undecodable_and_misattributed_payloads_and_keeps_receiving() {
    let (mut fast, endpoint) = fast_path().await;
    let raw = super::port(endpoint, super::NODE_A);
    raw.send(super::NODE_B, b"not-a-fast-path-frame").await.expect("delivered opaque payload");
    assert_eq!(received(&mut fast).await, None);
    assert_eq!(fast.undecodable(), 1);
    // Authenticated as node A, but the decoded frame names node C.
    fast.send_frame(&super::fast_frame(super::NODE_C, 2)).await.expect("delivered misattributed frame");
    assert_eq!(received(&mut fast).await, None);
    assert_eq!(fast.undecodable(), 2);

    let valid = super::fast_frame(super::NODE_A, 3);
    fast.send_frame(&valid).await.expect("acknowledged fast-path frame");
    assert_eq!(received(&mut fast).await, Some(valid));
    assert_eq!(fast.undecodable(), 2);
    assert_eq!(fast.inbound().dropped_frames(), 0, "ingress delivered every payload; the service dropped two");
}
