## Why

On the production Molten cohort `onix-home-lan-3vm-v1` (R3 = `9b6747e17`, `tickMs` 100), run `r3-20261201-snapshot-catch-up` stopped one of three members (SIGKILL, unit stopped, port closed) for 70 minutes. While it was down, successful writes on the two live members took p50 4.5 s and p90 7.9 s, against about 0.6 s with all three up, and throughput fell from 5.0 to about 0.7 ops/s. The slowdown stayed flat for the whole fault phase. The two live members held quorum throughout and the checker verdict was `valid`, so this is a liveness defect, not a safety one.

Confirmed in code at `9b6747e17`:

- **One round waits for every peer.** `execute_intents` (`src/fabric_consistency/raft/executor/batch.rs`) runs each run of consecutive `Send` effects as one round, `ports.send_round(&round).await`. Every other effect is an ordering barrier, so the transition's next effect, and the replica loop's next event, waits until every peer's part of the round has ended.
- **Peers run concurrently, each bounded by the full transport timeout.** `ReplicaTransportPort::send_round` (`src/fabric_consistency/raft/iroh/mod.rs`) calls `egress::send_round`, which spawns one task per peer and bounds each task by the transport timeout.
- **The dial has no bound of its own.** Every send dials a new connection: `ClientEndpoint::exchange_frame` → `run_client_exchange` (`src/fabric_transport/cross_process/iroh/parts/shell/{p006,p002}/body.rs`), and `endpoint.connect` there is bounded by that same transport timeout. A QUIC dial to a stopped member gets no handshake reply; Iroh does not act on ICMP, so the dial runs until that timeout [INFERENCE: matches the observed latency; not traced on the cohort].
- **The transport timeout is 1 s on the cohort, not 5 s.** The scout's `timeout_ms: 5000` is the cap: the recipe sets `timeout_ms: transport_timeout_ms(tick_ms)` (`src/reliability/service/recipe/network.rs`), which is `min(5000, ELECTION_MIN_TICKS (20) × tick_ms / 2)`, so 1,000 ms at `tickMs` 100. The ingress accept timeout reuses the same value (`src/reliability/service/setup/decoder.rs`).

So every round that addressed the stopped member held the leader for 1 s. A write needs at least one such round, and the 500 ms heartbeat adds another every interval. With four clients queued behind a serial replica loop, that gives the observed multi-second latencies [INFERENCE].

## What Changes

- **Three-step client exchange.** `exchange_frame` is now three steps in sequence and otherwise behaves as before:
  - `ClientEndpoint::bind` binds the local client endpoint, or reuses the bound one;
  - `BoundClient::dial` connects and authenticates;
  - `DialedExchange::exchange` carries the frame and awaits its acknowledgement.
- **A bounded send round with redial.** `PeerFanout` (`src/fabric_consistency/raft/iroh/round.rs`) owns the admitted peers and `ReplicaSendBounds`, all derived from the transport timeout:
  - the local bind runs first, outside the dial bound;
  - each dial is bounded by `timeout / REPLICA_DIAL_TIMEOUT_DIVISOR` (4);
  - each peer's part of the round, its exchange included, keeps the whole timeout;
  - a peer whose dials fail twice in a row (`REPLICA_SKIP_AFTER_FAILED_DIALS`) is skipped until one transport timeout has passed, and is then dialled again. While skipped, its sends fail as tolerated transport failures without a dial. A completed dial resets the count, and a local bind failure never counts.

  `ReplicaTransportPort` delegates `send_round` and `send` to it.
- **Admission.** `admit_failover` also denies a configuration whose `redial_after + dial + heartbeat` reaches the minimum election timeout, so a skipped follower hears its leader before it can campaign.
- **Tests:**
  - deterministic paused-time tests over a scripted `PeerLink`;
  - the existing live-transport, live-cluster and reliability service suites still pass.
- **Docs:**
  - the send-round bounds in `docs/distributed-system-fabric.md`, `docs/fabric-port-ownership.md` and `docs/chaoscontrol-guest-node.md`;
  - the timing notes in `live_cluster/setup/explicit.rs` and on `ReplicaTransportEffects`.

## Impact

- **Files**:
  - `src/fabric_consistency/raft/iroh/{mod.rs,egress.rs,round.rs}` and `src/fabric_consistency/raft/iroh/tests/{heartbeat.rs,reachability.rs}`, with the module mounts in `src/fabric_consistency/raft/{mod.rs,iroh/tests.rs}`;
  - `src/fabric_transport/cross_process/iroh/shell.rs` and `parts/shell/{p002,p006,p007}/body.rs`;
  - `src/reliability/service/setup/decoder.rs` (`admit_failover`) and `src/reliability/service/harness/scenarios/failover.rs`;
  - doc comments in `src/fabric_consistency/raft/executor/mod.rs` and `src/fabric_consistency/raft/live_cluster/setup/explicit.rs`, plus the three docs above.
- **Behaviour**:
  - A stopped peer costs a round at most 250 ms on the cohort (a quarter of 1 s), and only about once per 1.25 s, because between dials its sends are skipped.
  - A reachable peer's exchange, snapshot and catch-up frames included, still has the whole timeout.
  - Raft message-loss semantics, quorum logic, persistence barriers and effect-order recording are unchanged: a skipped or cut send is the same tolerated `ReplicaSendFailureObservation` as any lost send.
- **Rollout**: no wire, schema, signed-configuration or Nickel change. The new bounds are derived from the admitted transport timeout, so no new setting exists to admit. The new admission rule accepts every recipe configuration (10 + 2.5 + 5 of 20 ticks); only a hand-edited configuration with a heartbeat of 8 or more ticks against the recipe's timeout would now be denied.
- **Non-claims**:
  - No cohort rerun is part of this change; the expected latency recovery is not yet measured.
  - A connected peer that stalls its exchange still holds a round for the whole transport timeout.
  - A reachable peer whose dials exceed the dial bound twice in a row, for example behind its busy serial ingress, is skipped for one redial interval.
  - No PreVote, CheckQuorum, persistent per-peer connection or asynchronous send queue is added.
