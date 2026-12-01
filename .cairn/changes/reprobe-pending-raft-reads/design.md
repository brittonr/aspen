## Context

Linearizable reads follow Raft ReadIndex (`molten.consensus.linearizable_reads`):

- **Start:** the leader records a `PendingReplicaRead` with its term, required index and own acknowledgement, and sends one `ReadProbe` per peer.
- **Completion:** acknowledgements are counted per request ref, and a same-term quorum completes the read as `Current`.
- **Clearing:** pending reads are cleared only when the term changes, the leader steps down, or it drains or stops.
- **Refusal:** a read whose ref is already pending is refused as retryable, and so is any read once 128 are pending.

The TLA+ model (`verification/tla/AspenRaft.tla`) enables `SendReadProbe` whenever a read is pending. In the model a leader may therefore probe again at any time; the implementation probed only once.

The reliability host's `recover` takes `stable_membership_observations` quorum-read samples. Each sample is a `perform` read whose request ref hashes the run id, the operation id, the process, the object key and the function (`runtime/operation.rs`). The operation id was `recovery-sample-{n}`, the same in every recovery. The serve loop drains observations nobody waits for after every event (`runtime/listen.rs`), and `wait` discards observations for other refs, so a completed read cannot answer a later one; but a ref is refused while a read under it is pending, and acknowledgements are keyed by ref, not by read.

## Decisions

### Decision: A heartbeat probes every pending read again

**Choice:**
- `client::reprobe_pending_reads(state, budget)` returns `ReadProbe` sends for each current-term pending read, addressed to every voter that has not acknowledged it. Reads go in request-ref order, peers in membership order, and the list is cut at `budget`.
- `election::handle_heartbeat_timeout` sets `budget` to `max_effects_per_step` minus the appends and the heartbeat timer, and places the probes between the appends and `ArmHeartbeatTimer`.
- `begin_linearizable_read` and the re-probe build the message with the same helper, `read_probe`, which carries the read's original `required_index`.

**Rationale:**
- This is etcd's answer as well: a leader rebroadcasts its pending read context with each heartbeat.
- A heartbeat transition has no durable effects, so the executor adds no intent fences, and the budget computed in the core is exact.
- Followers already acknowledge any current-term `ReadProbe` and leaders ignore acknowledgements for unknown refs, so a repeated probe needs no protocol change.

**Alternatives rejected:**
- **A host-issued read cancellation:** a new replica event through the executor and validation, and it still leaves a read stranded if the host stops waiting for any other reason.
- **Expiring pending reads after a number of heartbeats:** changes `PendingReplicaRead` and its canonical state.
- **CheckQuorum step-down:** a separate liveness and availability decision with its own model obligations.

### Decision: Each recovery reads under its own refs

**Choice:** `Host` counts its recoveries in `recovery_rounds`. `recover` takes the next round and names its samples `recovery-{round}-sample-{n}`.

**Rationale:**
- With the core fix alone, a recovery under a reused ref is still refused while the earlier read under that ref is pending: one heartbeat once a quorum is back, and for as long as it is not. And because acknowledgements are keyed by ref, a late acknowledgement for the earlier read would count toward the later one. Per-round refs remove both for recoveries.
- A per-process counter is deterministic, unlike a random nonce. Pending reads and the observation channel don't survive a host restart, so the counter may start at zero again.
- The ids stay well inside the protocol's 256-byte operation-id bound.

### Decision: Prove it where it failed

**Choice:**
- **Raft core tests:** the lost-probe sequence, the effect bound, and the five-voter partial acknowledgement.
- **Multi-process harness scenario** (`scenarios/majority.rs`):
  - node A ticks at 100 ms and the followers at 500 ms, so node A leads, and after their restart the followers rejoin its term instead of electing;
  - a recovery through node A while both followers are down;
  - recovery through node A after they restart, still in node A's term.
- **VM check:**
  - finds the cohort's leader from the advisory `leader_id` of unchallenged probes (`harden-live-cohort-campaign-recovery`);
  - stops the two followers first, then the leader and one follower.

**Rationale:** The harness scenario fails on the unfixed tree: every recovery after the restart is refused until the 60 s bound. The VM check had passed or hung depending on which member happened to lead. It now runs both cases on every run.

## Risks / Trade-offs

- **More sends while partitioned.** A leader with pending reads and unreachable peers sends their probes on every heartbeat. Each peer's sends run sequentially within one transport timeout per round, so a round is no longer than before.
- **Tight effect bounds.** At the three-voter minimum bound, three probes fit per heartbeat; at the five-voter minimum, three of a read's four peers. A budget too small for every pending read keeps sending the same prefix until those reads complete. The admitted live profile (`max_effects_per_step = 128`) probes 62 reads per heartbeat with three voters.
- **Trace change.** A heartbeat taken while a read is pending now carries extra `Send` effects. No frozen fixture records such a heartbeat; the full `nextest` CI profile is the check.
- **Acknowledgements are keyed by ref (pre-existing).** A late acknowledgement for an earlier read can complete a later read under the same ref in the same term; the TLA model gives every read its own id and does not cover this. Re-probes add duplicate acknowledgements but no new kind of completion. Recoveries now read under per-round refs, and client reads carry per-operation ids; keying acknowledgements by read is left out of this change.

## Open questions

None.
