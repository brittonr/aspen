//! Explicit cohort members: their own keys, addresses and tick instead of the deterministic
//! loopback test peers.

use super::*;

/// An explicit cohort member's own dialing capability, client bind address, timer tick and
/// transport send bound.
pub(in crate::fabric_consistency::raft) struct ExplicitNodeTransport {
    pub(in crate::fabric_consistency::raft) capability: crate::fabric_transport::EndpointCapability,
    pub(in crate::fabric_consistency::raft) bind_addr: std::net::SocketAddr,
    pub(in crate::fabric_consistency::raft) tick: std::time::Duration,
    pub(in crate::fabric_consistency::raft) send_timeout: std::time::Duration,
}

/// Start (or, with `is_recovery`, reopen) one explicit cohort member at its own durability root.
pub(in crate::fabric_consistency::raft) async fn build_explicit_node_at_root(
    group: &crate::fabric_consistency::Group,
    node_id: &str,
    listener: crate::fabric_transport::Listener,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    durability_root: &std::path::Path,
    explicit: (&ExplicitNodeTransport, bool),
) -> crate::error::Result<Node> {
    let (transport, is_recovery) = explicit;
    let mode = if is_recovery {
        NodeStartupMode::Recover
    } else {
        NodeStartupMode::Fresh
    };
    let start = NodeStart {
        explicit: Some(transport),
        ..NodeStart::at_root(mode)
    };
    build_node_with_root(group, node_id, listener, endpoints, durability_root, start).await
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[tokio::test]
async fn explicit_node_denies_an_unadmitted_unicast_dialer_before_durable_state() {
    let group = super::super::super::tests::active_group();
    let listener = crate::fabric_transport::cross_process::tests::listener_with_secret(29).await;
    let peer = crate::fabric_transport::cross_process::tests::listener_with_secret(31).await;
    let endpoints = std::collections::BTreeMap::from([
        ("node-a".to_string(), listener.handoff().clone()),
        ("node-b".to_string(), peer.handoff().clone()),
    ]);
    let capability = crate::fabric_transport::EndpointCapability::from_secret_bytes(
        [5; 32],
        super::super::super::tests::test_ref("explicit-dialer"),
    )
    .expect("dialer capability");
    let explicit = ExplicitNodeTransport {
        capability,
        bind_addr: std::net::SocketAddr::from(([10, 0, 0, 9], 0)),
        tick: std::time::Duration::from_millis(100),
        send_timeout: std::time::Duration::from_secs(1),
    };
    let root = crate::test_support::process_workspace("explicit-node-denial").expect("workspace");
    let durability = root.join("node-a");
    let denied = build_explicit_node_at_root(&group, "node-a", listener, &endpoints, &durability, (&explicit, false))
        .await
        .err()
        .expect("unadmitted unicast dialer must deny");
    assert!(denied.to_string().contains("admitted unicast bind"), "{denied}");
    assert!(!durability.exists(), "denial precedes durable state");
}
