//! Explicit cohort members: their own keys, addresses and tick instead of the deterministic
//! loopback test peers.

use super::*;

/// An explicit cohort member's own dialing capability, client bind address, timer tick,
/// transport send bound and election timeout bounds in ticks.
pub(in crate::fabric_consistency::raft) struct ExplicitNodeTransport {
    pub(in crate::fabric_consistency::raft) capability: crate::fabric_transport::EndpointCapability,
    pub(in crate::fabric_consistency::raft) bind_addr: std::net::SocketAddr,
    pub(in crate::fabric_consistency::raft) tick: std::time::Duration,
    pub(in crate::fabric_consistency::raft) send_timeout: std::time::Duration,
    pub(in crate::fabric_consistency::raft) election_ticks: (u64, u64),
}

/// Election bounds whose minimum outlasts one send round: the fewest whole ticks longer than
/// `send_timeout`, up to twice that. A replica's turn awaits its send round for up to the send
/// bound, so a shorter election timeout expires inside the round. Candidates that wait out the
/// same unreachable peer then restart their elections together and split the vote every term,
/// which the randomized timeout can no longer break.
// r[impl molten.consensus.raft_replication_and_recovery_liveness]
pub(in crate::fabric_consistency::raft) fn election_ticks_above(
    tick: std::time::Duration,
    send_timeout: std::time::Duration,
) -> crate::error::Result<(u64, u64)> {
    if tick.is_zero() {
        return Err(crate::error::Failure::invalid_harness("explicit cohort tick must be positive"));
    }
    let minimum = u64::try_from(send_timeout.as_nanos() / tick.as_nanos())
        .ok()
        .and_then(|send_ticks| send_ticks.checked_add(1))
        .ok_or_else(|| crate::error::Failure::invalid_harness("explicit cohort send bound exceeds the tick range"))?;
    let maximum = minimum
        .checked_mul(2)
        .ok_or_else(|| crate::error::Failure::invalid_harness("explicit cohort election bound overflow"))?;
    Ok((minimum, maximum))
}

impl ExplicitNodeTransport {
    /// Deny election bounds whose minimum does not outlast one send round.
    fn validate(&self) -> crate::error::Result<()> {
        let minimum = u32::try_from(self.election_ticks.0).ok().and_then(|ticks| self.tick.checked_mul(ticks));
        if minimum.is_none_or(|minimum| minimum <= self.send_timeout) {
            return Err(crate::error::Failure::invalid_harness(
                "explicit cohort election minimum must outlast the transport send bound",
            ));
        }
        Ok(())
    }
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
    transport.validate()?;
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

#[cfg(test)]
fn explicit_transport(election_ticks: (u64, u64)) -> ExplicitNodeTransport {
    let capability = crate::fabric_transport::EndpointCapability::from_secret_bytes(
        [5; 32],
        super::super::super::tests::test_ref("explicit-dialer"),
    )
    .expect("dialer capability");
    ExplicitNodeTransport {
        capability,
        bind_addr: std::net::SocketAddr::from(([10, 0, 0, 9], 0)),
        tick: std::time::Duration::from_millis(100),
        send_timeout: std::time::Duration::from_secs(1),
        election_ticks,
    }
}

#[cfg(test)]
async fn denied_explicit_start(explicit: &ExplicitNodeTransport, label: &str) -> (String, bool) {
    let group = super::super::super::tests::active_group();
    let listener = crate::fabric_transport::cross_process::tests::listener_with_secret(29).await;
    let peer = crate::fabric_transport::cross_process::tests::listener_with_secret(31).await;
    let endpoints = std::collections::BTreeMap::from([
        ("node-a".to_string(), listener.handoff().clone()),
        ("node-b".to_string(), peer.handoff().clone()),
    ]);
    let root = crate::test_support::process_workspace(label).expect("workspace");
    let durability = root.join("node-a");
    let denied = build_explicit_node_at_root(&group, "node-a", listener, &endpoints, &durability, (explicit, false))
        .await
        .err()
        .expect("explicit start must deny");
    (denied.to_string(), durability.exists())
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[tokio::test]
async fn explicit_node_denies_an_unadmitted_unicast_dialer_before_durable_state() {
    let election = election_ticks_above(std::time::Duration::from_millis(100), std::time::Duration::from_secs(1))
        .expect("election bounds");
    let (denied, is_durable) = denied_explicit_start(&explicit_transport(election), "explicit-node-denial").await;
    assert!(denied.contains("admitted unicast bind"), "{denied}");
    assert!(!is_durable, "denial precedes durable state");
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn election_bounds_outlast_one_send_round() {
    let tick = std::time::Duration::from_millis(200);
    let send = std::time::Duration::from_secs(1);
    assert_eq!(election_ticks_above(tick, send).expect("bounds"), (6, 12));
    let uneven = election_ticks_above(tick, std::time::Duration::from_millis(1_100)).expect("bounds");
    assert_eq!(uneven, (6, 12));
    assert!(election_ticks_above(std::time::Duration::ZERO, send).is_err());
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[tokio::test]
async fn explicit_node_denies_an_election_minimum_within_the_send_bound_before_durable_state() {
    // Ten 100 ms ticks equal the 1 s send bound: a candidate's timer would expire inside its round.
    let (denied, is_durable) = denied_explicit_start(&explicit_transport((10, 20)), "explicit-election-denial").await;
    assert!(denied.contains("election minimum must outlast"), "{denied}");
    assert!(!is_durable, "denial precedes durable state");
}
