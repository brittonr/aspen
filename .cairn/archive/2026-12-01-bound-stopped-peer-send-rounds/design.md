## Context

The live Raft executor runs each transition's effects in order:

- **Barriers.** Every effect other than a send — persistence, timers, application, control — is an ordering barrier.
- **Rounds.** The consecutive sends between two barriers form one round: `ReplicaTransportEffects::send_round`.
- **Results.** The round returns one result per envelope, in round order. `Progress::record_round` records a successful send as an observation and a failed one as a tolerated `ReplicaSendFailureObservation`, both in effect order.

The Iroh transport ran one task per peer, bounded by the transport timeout. Each envelope dialled a fresh connection (`ClientEndpoint::exchange_frame`) whose connect step had that same timeout.

- **Recipe timeout.** In the reliability recipe the transport timeout `T` is half the minimum election timeout, capped at 5 s: 1 s at the cohort's 100 ms tick. Its heartbeat is 5 ticks (500 ms) and its election minimum 20 ticks (2 s). Admission (`admit_failover`) requires `T` below the minimum election timeout.
- **Serial ingress.** The receiving node's ingress accepts connections one at a time, each with accept timeout `T`, so a dial to a live but busy peer can wait behind another connection for up to `T`.
- **No PreVote.** A voter that hears no leader within its election timeout deposes the leader.

## Decisions

### Decision: Bound the dial apart from the bind and the exchange

**Choice:**
- `ClientEndpoint::exchange_frame` is now three steps:
  - `bind` returns a `BoundClient`, binding the local endpoint if needed with its bounded retry;
  - `BoundClient::dial` does the admission checks, connects and authenticates, and returns a `DialedExchange`;
  - `DialedExchange::exchange` carries the frame.

  Each step keeps its own per-step timeout, as before.
- `PeerFanout` binds within the transport timeout first, then wraps only the dial in `tokio::time::timeout(bounds.dial, …)`, so a dial that has not finished in time is dropped.
- A peer's whole chain of envelopes keeps `bounds.exchange`, the transport timeout.

**Rationale:**
- **The defect is a dial that never completes.** A stopped peer never answers. A handshake to a live peer takes a few milliseconds on the cohort (RTT p99 at most 6.3 ms) unless its serial ingress is busy. Frames, especially snapshot and catch-up chunks, can legitimately take most of the timeout. One bound for both forced a choice between stalling on stopped peers and cutting large frames.
- **A local bind failure is not about any peer.** Keeping the endpoint bind, with its up to 16 retries, outside the dial bound means a slow or failed rebind can never cut a dial, or make a peer look unreachable.
- **Testability.** Splitting at the shell keeps the bound in the Raft transport, where `PeerLink` makes it testable with a scripted link on paused time, while the real Iroh path stays unchanged.

**Alternatives rejected:**
- **A connect-timeout argument on `exchange_frame`:** the bound would live inside the shell, so it could only be tested with real sockets and wall-clock time.
- **A dial bound in the signed configuration and Nickel recipe:** adds a schema field for a value already determined by the admitted timeout.

### Decision: Derive the bounds from the transport timeout and admit the silence they allow

**Choice:**
- `ReplicaSendBounds::from_transport_timeout(T)` gives `exchange = T`, `dial = T / REPLICA_DIAL_TIMEOUT_DIVISOR` (4) and `redial_after = T`. A zero timeout, or one that leaves no dial bound (under 4 ns), is denied.
- `ReplicaTransportPort::new` keeps its signature and derives the bounds itself.
- `admit_failover` also denies a configuration where `redial_after + dial + heartbeat` reaches the minimum election timeout (`redial-not-below-election-timeout`).

**Rationale:**
- At the cohort's 1 s timeout the dial bound is 250 ms, about 40 times the cohort's RTT p99.
- **The silence bound.** A skipped follower hears its leader again at most `redial_after + dial` plus one heartbeat period after it was skipped. Keeping that below the minimum election timeout means neither a skipped live follower nor a restarted voter times out before the leader reaches it. On the cohort that is 1 s + 250 ms + 500 ms = 1.75 s, under 2 s.
- **Where the bound holds.** The recipe always satisfies it (10 + 2.5 + 5 of 20 ticks), and admission now checks it for every reliability configuration. Explicit live cohorts (`ExplicitNodeTransport::new`) require an election minimum above twice the send bound plus the heartbeat, which implies it. `ReplicaTransportPort::new` on its own does not check it.

### Decision: Skip a peer only after two failed dials in a row, until its redial time

**Choice:**
- `PeerFanout` counts each peer's consecutive failed dials; a completed dial resets the count, and a local bind failure leaves it unchanged.
- At `REPLICA_SKIP_AFTER_FAILED_DIALS` (2) the peer gets a Tokio `sleep(redial_after)` timer. Each round first releases the peers whose timer has fired, polling each timer once without blocking (as the ingress pump polls its window). No clock is read directly.
- A send to a skipped peer fails at once with a classified `TransportFailure`, with no dial. In the round where a peer's dial fails, its later envelopes fail the same way.
- A released peer is dialled on the next round. Its count stays, so one more failure skips it again, and a completed dial clears it.

**Rationale:**
- **Why skip at all.** A dial bound alone still charges every round that addresses the stopped peer. Under write load with a 500 ms heartbeat, that keeps the leader blocked for a large share of the time. With redial, the stopped peer is dialled about once per 1.25 s and blocks at most 250 ms of that, about 20% in the worst case, against nearly all of it before.
- **Why two failures.** One slow dial to a live follower, for example one queued behind its serial ingress for more than the dial bound, must not silence that follower for a whole redial interval. A stopped peer fails every dial, so the second failure follows one round later.
- **Never permanent.** A skipped peer is always dialled again after one redial interval.

**Alternatives rejected:**
- **Counting rounds instead of time:** how often the peer is dialled would scale with write load, and recovery time would depend on traffic.
- **Fire-and-forget sends or per-peer queues:** results would arrive after later barriers, which breaks effect-order recording and deterministic replay.
- **Persistent per-peer connections:** a larger transport redesign that does not remove the stopped-peer dial.

### Decision: Prove it on scripted peers and paused time

**Choice:**
- `iroh/tests/reachability.rs` (mounted as `iroh_reachability_tests`) drives `PeerFanout` with a scripted `PeerLink` on `#[tokio::test(start_paused = true)]`:
  - the derived bounds (250 ms for 1 s, and 0 s and 3 ns denied);
  - a peer whose dial never completes ends the executor's heartbeat round at the dial bound, while the live peer's dial starts with the round, with one tolerated failure and the live peer's send observed;
  - a slow connected exchange (800 ms, against a 250 ms dial bound) is delivered;
  - one failed dial never skips the next round, a completed dial resets the count, and two in a row skip;
  - a skipped peer is still skipped 1 ms before its redial time, then dialled and delivered;
  - local bind failures dial nothing and never count against a peer.
- `LeaderPorts` in `iroh/tests/heartbeat.rs` becomes generic over its transport, so the executor test reuses it. Its real-Iroh test uses an 8 s timeout, so the stopped peer's 2 s dial bound exceeds the 1 s bound on the live follower hearing the heartbeat, and a serialised round still fails it.
- `scenarios/failover.rs` admits the recipe at a 7-tick heartbeat and denies an 8-tick one.

**Rationale:** Virtual time makes every bound exact and the tests deterministic. The real Iroh path stays covered by the existing transport tests (`iroh/tests/{egress,heartbeat,auth}.rs`, `fabric_transport::cross_process`), the live cluster tests, and the reliability harness's down-voter scenario.

## Risks / Trade-offs

- **A slow but reachable peer.** A live peer whose dials exceed the dial bound twice in a row, for example behind a busy serial ingress, is skipped for one redial interval. Admission keeps that silence below the election minimum, but a follower whose dials kept failing would eventually campaign.
- **Delayed catch-up after a restart.** A restarted member is dialled again only after its redial time: at most `redial_after + dial`, 1.25 s on the cohort.
- **A stalled connected peer.** A connected peer that never acknowledges still holds the round for the whole timeout, as before. The `T` check in `admit_failover` and the election floor in `ExplicitNodeTransport::new` still cover that worst case.
- **A failed local bind.** Every send of the round fails while the client endpoint cannot bind. No peer is skipped for it, so the next round tries again.

## Open questions

- A multi-process harness latency assertion is not added. `scenarios/failover.rs` already runs two recipe hosts with the first voter down, but its processes run on wall-clock time, so a per-round latency bound there would depend on host load. The cohort rerun is the measurement.
