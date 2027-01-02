//! Explicit cohort members: their own keys, addresses and tick instead of the deterministic
//! loopback test peers.

use super::*;

/// How many times the slowest leader contact interval the election minimum must exceed.
const ELECTION_SLACK_FACTOR: u32 = 2;

/// An explicit cohort member's own dialing capability, client bind address, timer tick,
/// transport send bound and election timeout bounds in ticks. Only [`ExplicitNodeTransport::new`]
/// builds one outside this module, and it derives the election bounds itself.
pub(in crate::fabric_consistency::raft) struct ExplicitNodeTransport {
    pub(super) capability: crate::fabric_transport::EndpointCapability,
    pub(super) bind_addr: std::net::SocketAddr,
    pub(super) tick: std::time::Duration,
    pub(super) send_timeout: std::time::Duration,
    pub(super) election_ticks: (u64, u64),
}

/// The longest a follower waits between leader messages while a peer is unreachable, scaled by
/// [`ELECTION_SLACK_FACTOR`]: a leader re-arms its heartbeat only after its send round, and a
/// round in which a peer does not answer lasts the full send bound. `None` on overflow.
fn election_floor(tick: std::time::Duration, send_timeout: std::time::Duration) -> Option<std::time::Duration> {
    let heartbeat = tick.checked_mul(u32::try_from(LIVE_HEARTBEAT_TICKS).ok()?)?;
    send_timeout.checked_add(heartbeat)?.checked_mul(ELECTION_SLACK_FACTOR)
}

/// Election bounds whose minimum is the fewest whole ticks longer than the election floor, up to
/// twice that.
fn election_ticks_above_floor(
    tick: std::time::Duration,
    send_timeout: std::time::Duration,
) -> crate::failures::Result<(u64, u64)> {
    if tick.is_zero() {
        return Err(crate::failures::Failure::invalid_harness("explicit cohort tick must be positive"));
    }
    let minimum = election_floor(tick, send_timeout)
        .and_then(|floor| floor.as_nanos().checked_div(tick.as_nanos()))
        .and_then(|floor_ticks| u64::try_from(floor_ticks).ok())
        .and_then(|floor_ticks| floor_ticks.checked_add(1))
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("explicit cohort send bound exceeds the tick range")
        })?;
    let maximum = minimum
        .checked_mul(2)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("explicit cohort election bound overflow"))?;
    Ok((minimum, maximum))
}

impl ExplicitNodeTransport {
    /// A member's transport with election bounds derived from its tick, send bound and the
    /// live-cluster heartbeat, checked against the admitted time profile.
    ///
    /// A stopped peer costs a leader's send round at most the round's dial bound (a quarter of
    /// the send bound), but a connected peer that stalls its exchange holds the round for the
    /// full send bound, and the leader re-arms its heartbeat only after the round, so followers
    /// may hear from it only once per send bound plus heartbeat period; while any node's round is
    /// blocked, the other nodes' election timers keep running.
    /// An election minimum within that interval lets a follower time out between heartbeats and,
    /// with no PreVote, depose a healthy leader with its higher term, and lets the other nodes'
    /// timers expire during a candidate's blocked round, so elections restart together and split
    /// the vote. The minimum therefore exceeds [`ELECTION_SLACK_FACTOR`] times that interval.
    // r[impl molten.consensus.raft_replication_and_recovery_liveness]
    pub(in crate::fabric_consistency::raft) fn new(
        capability: crate::fabric_transport::EndpointCapability,
        bind_addr: std::net::SocketAddr,
        tick: std::time::Duration,
        send_timeout: std::time::Duration,
    ) -> crate::failures::Result<Self> {
        let transport = Self {
            capability,
            bind_addr,
            tick,
            send_timeout,
            election_ticks: election_ticks_above_floor(tick, send_timeout)?,
        };
        transport.validate(timer_profile().max_span_ticks)?;
        Ok(transport)
    }

    /// Deny election bounds whose minimum does not exceed the election floor, whose maximum is
    /// below the minimum, or whose maximum exceeds the time profile's duration cap.
    fn validate(&self, max_span_ticks: u64) -> crate::failures::Result<()> {
        let (minimum, maximum) = self.election_ticks;
        let floor = election_floor(self.tick, self.send_timeout);
        let shortest = u32::try_from(minimum).ok().and_then(|ticks| self.tick.checked_mul(ticks));
        let is_above_floor = matches!((shortest, floor), (Some(shortest), Some(floor)) if shortest > floor);
        if !is_above_floor {
            return Err(crate::failures::Failure::invalid_harness(
                "explicit cohort election minimum must exceed twice one send round plus a heartbeat",
            ));
        }
        if maximum < minimum {
            return Err(crate::failures::Failure::invalid_harness(
                "explicit cohort election maximum is below its minimum",
            ));
        }
        if maximum > max_span_ticks {
            return Err(crate::failures::Failure::invalid_harness(
                "explicit cohort election maximum exceeds the admitted time profile",
            ));
        }
        debug_assert!(maximum >= minimum);
        debug_assert!(maximum <= max_span_ticks);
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
) -> crate::failures::Result<Node> {
    let (transport, is_recovery) = explicit;
    transport.validate(timer_profile().max_span_ticks)?;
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
mod tests {
    use super::*;

    fn dialer() -> crate::fabric_transport::EndpointCapability {
        crate::fabric_transport::EndpointCapability::from_secret_bytes(
            [5; 32],
            crate::fabric_consistency::raft::tests::test_ref("explicit-dialer"),
        )
        .expect("dialer capability")
    }

    /// A 100 ms tick, 1 s send bound transport with the given election bounds, bypassing the
    /// constructor's derivation so that weaker bounds reach `validate()`.
    fn explicit_transport(election_ticks: (u64, u64)) -> ExplicitNodeTransport {
        ExplicitNodeTransport {
            capability: dialer(),
            bind_addr: std::net::SocketAddr::from(([10, 0, 0, 9], 0)),
            tick: std::time::Duration::from_millis(100),
            send_timeout: std::time::Duration::from_secs(1),
            election_ticks,
        }
    }

    struct TimingMillis {
        tick: u64,
        send: u64,
    }

    /// A transport whose election bounds the constructor derives from its tick and send bound.
    fn derived(timing: TimingMillis) -> ExplicitNodeTransport {
        let bind_addr = std::net::SocketAddr::from(([10, 0, 0, 9], 0));
        let tick = std::time::Duration::from_millis(timing.tick);
        let send_timeout = std::time::Duration::from_millis(timing.send);
        ExplicitNodeTransport::new(dialer(), bind_addr, tick, send_timeout).expect("transport")
    }

    async fn denied_explicit_start(
        explicit: &ExplicitNodeTransport,
        label: &str,
    ) -> crate::failures::Result<(String, bool)> {
        let group = crate::fabric_consistency::raft::tests::active_group();
        let listener = crate::fabric_transport::cross_process::tests::listener_with_secret(29).await?;
        let peer = crate::fabric_transport::cross_process::tests::listener_with_secret(31).await?;
        let endpoints = std::collections::BTreeMap::from([
            ("node-a".to_string(), listener.handoff().clone()),
            ("node-b".to_string(), peer.handoff().clone()),
        ]);
        let root = crate::test_support::process_workspace(label).expect("workspace");
        let durability = root.join("node-a");
        let denied =
            build_explicit_node_at_root(&group, "node-a", listener, &endpoints, &durability, (explicit, false))
                .await
                .err()
                .expect("explicit start must deny");
        Ok((denied.to_string(), durability.exists()))
    }

    fn denial(election_ticks: (u64, u64)) -> String {
        let cap = timer_profile().max_span_ticks;
        explicit_transport(election_ticks)
            .validate(cap)
            .expect_err("weaker election bounds must deny")
            .to_string()
    }

    // r[verify molten.testing.chaoscontrol_smr_profile]
    #[tokio::test]
    async fn explicit_node_denies_an_unadmitted_unicast_dialer_before_durable_state() {
        let (denied, is_durable) =
            denied_explicit_start(&derived(TimingMillis { tick: 100, send: 1_000 }), "explicit-node-denial")
                .await
                .expect("denied start");
        assert!(denied.contains("admitted unicast bind"), "{denied}");
        assert!(!is_durable, "denial precedes durable state");
    }

    // r[verify molten.consensus.raft_replication_and_recovery_liveness]
    #[test]
    fn derived_election_minimum_is_the_fewest_ticks_above_twice_a_blocked_heartbeat_interval() {
        // 2 × (1 s + 100 ms) = 2.2 s = 22 ticks; 200 ms: 2 × 1.2 s = 12 ticks.
        assert_eq!(derived(TimingMillis { tick: 100, send: 1_000 }).election_ticks, (23, 46));
        assert_eq!(derived(TimingMillis { tick: 200, send: 1_000 }).election_ticks, (13, 26));
        // 77 ms does not divide the bound: 2 × 1.077 s = 2.154 s lies inside tick 28 (2.156 s).
        let uneven = derived(TimingMillis { tick: 77, send: 1_000 });
        assert_eq!(uneven.election_ticks, (28, 56));
        let floor = election_floor(uneven.tick, uneven.send_timeout).expect("floor");
        assert!(uneven.tick * 28 > floor, "{floor:?}");
        assert!(uneven.tick * 27 <= floor, "{floor:?}");
        // The guest's fastest and slowest ticks (send bound 1 s and 4 ticks) stay within the
        // live time profile's cap.
        assert_eq!(derived(TimingMillis { tick: 50, send: 1_000 }).election_ticks, (43, 86));
        assert_eq!(
            derived(TimingMillis {
                tick: 10_000,
                send: 40_000
            })
            .election_ticks,
            (11, 22)
        );
        let zero =
            ExplicitNodeTransport::new(dialer(), uneven.bind_addr, std::time::Duration::ZERO, uneven.send_timeout);
        assert!(zero.is_err());
    }

    // r[verify molten.consensus.raft_replication_and_recovery_liveness]
    #[test]
    fn validate_denies_the_floor_itself_the_send_round_bound_and_an_uncapped_maximum() {
        let cap = timer_profile().max_span_ticks;
        assert!(explicit_transport((23, 46)).validate(cap).is_ok());
        // Equality: 22 ticks of 100 ms are exactly twice one blocked send round plus a heartbeat.
        assert!(denial((22, 44)).contains("must exceed twice one send round"));
        // The previous ⌊send / tick⌋ + 1 bound: 11 ticks, 100 ms longer than the send bound alone.
        assert!(denial((11, 22)).contains("must exceed twice one send round"));
        assert!(denial((23, 22)).contains("maximum is below"));
        assert!(denial((23, cap + 1)).contains("admitted time profile"));
        assert!(denial((u64::MAX, u64::MAX)).contains("must exceed twice one send round"));
    }

    // r[verify molten.consensus.raft_replication_and_recovery_liveness]
    #[tokio::test]
    async fn explicit_node_denies_an_election_minimum_at_the_floor_before_durable_state() {
        let (denied, is_durable) = denied_explicit_start(&explicit_transport((22, 44)), "explicit-election-denial")
            .await
            .expect("denied election");
        assert!(denied.contains("must exceed twice one send round"), "{denied}");
        assert!(!is_durable, "denial precedes durable state");
        let cap = timer_profile().max_span_ticks;
        let (denied, is_durable) = denied_explicit_start(&explicit_transport((23, cap + 1)), "explicit-cap-denial")
            .await
            .expect("denied cap");
        assert!(denied.contains("admitted time profile"), "{denied}");
        assert!(!is_durable, "denial precedes durable state");
    }

    // r[verify molten.consensus.raft_replication_and_recovery_liveness]
    #[test]
    fn timer_configuration_carries_the_explicit_tick_and_election_bounds() {
        let group = crate::fabric_consistency::raft::tests::active_group();
        let entropy = crate::fabric_consistency::raft::tests::test_ref("explicit-entropy");
        let explicit = derived(TimingMillis { tick: 77, send: 1_000 });
        let config = time_config(&group, "node-a", timer_profile(), entropy.clone(), Some(&explicit));
        let carried =
            (config.tick_duration, config.heartbeat_ticks, config.election_min_ticks, config.election_max_ticks);
        assert_eq!(carried, (std::time::Duration::from_millis(77), LIVE_HEARTBEAT_TICKS, 28, 56));
        let loopback = time_config(&group, "node-a", timer_profile(), entropy.clone(), None);
        let carried = (loopback.tick_duration, loopback.election_min_ticks, loopback.election_max_ticks);
        let ten_seconds = std::time::Duration::from_secs(LIVE_TICK_SECONDS);
        assert_eq!(carried, (ten_seconds, LIVE_ELECTION_MIN_TICKS, LIVE_ELECTION_MAX_TICKS));
        // The live time profile admits the derived bounds when the Tokio time port starts.
        assert!(time_for(&group, "node-a", timer_profile(), entropy, Some(&explicit)).is_ok());
    }
}
