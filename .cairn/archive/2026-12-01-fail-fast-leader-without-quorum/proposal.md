## Why

On 2026-12-01 the R5 `majority-stop` campaign on the production cohort (onix-home-lan-3vm-v1, `b79168877`, run `r5-20261201-majority-stop`) stopped two of three members, and the survivor was the leader. Client writes sent to it were accepted and never answered: each ended uncertain at the 10 s request deadline. The host serves one public operation at a time, so the planned 5 s fault phase took 100 s, with 25 uncertain outcomes (`history:bounds`, `intake-denied:RailViolations`). After both followers restarted, no member reached ready within 30 s and every final read failed. With a follower as the survivor (R3, R4) the same campaign recovered in seconds, because a follower answers at once.

The cause is in the Raft core and its host:

- **A leader keeps taking work it cannot complete.** `client::handle_proposal` appends and `client::handle_read` records a pending read whenever the replica leads; nothing tells a leader that no quorum has answered it for a long time. Without a quorum the entry cannot commit and the read cannot complete, so the host's `wait` (`src/reliability/service/host/runtime/operation.rs`) holds its only serving slot until the request deadline.
- **Reads pile up.** Every read attempted during the outage becomes pending. At 128 pending reads the leader refuses every read until heartbeat re-probes complete some (a non-claim of `reprobe-pending-raft-reads`).

## What Changes

- **Raft core:** a leader records, in its own heartbeats, when each peer last acknowledged its term (the votes that elected it, then every current-term append, read or snapshot response): `ReplicaState::quorum_contact`. The window is the minimum election timeout rounded up to whole heartbeats (`acknowledgement_window`), so no new constant. While no quorum acknowledged within it the leader is cut off (`is_cut_off_leader`) and refuses new linearizable reads as retryable before recording or probing them. It still appends every proposal at its next index: the consensus fast path assigns a command its log position before proposing it, and a refused proposal would hand that position to a later command. It keeps its role and term, so the first acknowledgements of returning followers restore service.
- **Reliability host:** `perform` refuses an operation at a cut-off leader with the definite diagnostic `protocol::LEADER_WITHOUT_QUORUM` (`leader-without-quorum-contact`), after the write fence has judged a signed write and before any replica effect, so writes are refused before they are proposed. An operation already waiting when contact ends is answered at once, a write as uncertain and a read as a failure.
- **Tests:** core tests in three- and five-voter groups (reads refused, proposals still appended at the next index) and a bounded Hegel property; a multi-process harness scenario that holds a leader-survivor majority stop for six election timeouts under four clients and then recovers.
- **Docs:** `docs/distributed-system-fabric.md` (leader quorum contact) and `docs/raft-tla.md` (why neither `AspenRaft.tla` nor the fast-path model needs a change).

A first version also refused proposals in the core and widened the fast-path exploration's expectation for the planted `AcknowledgeBeforePersist` defect after five-voter seed 12 fired `CommittedOrderAgreement`. Review showed that was a real violation, not a schedule shift: a cut-off leader refused a proposal the fast path had already fast-committed at its position, and a later command took that position. A sweep without any planted defect (seeds 48..1048) found 44 unsafe runs with the core refusal and 0 without it (three voters steady 7, five steady 30, five fault 7). The core proposal refusal is removed, the exploration's expectations are unchanged from the base tree, and the sweep is rerun on the final code.

## Impact

- **Files**:
  - `crates/molten-raft-core/src/{admission.rs,model/status.rs,transition.rs}`, `transition/{client,election,validation}.rs`, `transition/election/quorum.rs`, `transition/message/replication.rs`, with tests in `tests/steps/{outage,voters}.rs` and `tests/steps.rs`;
  - `src/fabric_consistency/raft/{mod.rs,executor/effects.rs,parts/recovery/p000/body.rs}`, `src/fabric_simulation/fastpath/model/membership.rs` (reset);
  - `src/reliability/public/protocol.rs`, `src/reliability/service/host/runtime/operation.rs`, `src/reliability/service/harness/{mod.rs,scenarios/survivor.rs}`;
  - `docs/distributed-system-fabric.md`, `docs/raft-tla.md`.
- **Testing**: the `molten-raft-core` suite; the reliability harness scenarios; the Raft shell, fast-path simulation and replay-check suites; a no-defect fast-path sweep over seeds 48..1048; Clippy, Octet, `cargo fmt`; the flake checks `inherited-tracey-debt`, `production-raft-model`, `consensus-fastpath-model-parity` and `nixos-vm-molten-coordination`; strict Cairn validation and the three gates.
- **Behaviour**:
  - A leader that has heard from no quorum for one election timeout (2 s at the reliability recipe's tick) to one heartbeat more refuses linearizable reads as retryable. It appends proposals as before. A leader a quorum answers is unchanged.
  - The reliability host answers writes, reads and setup at such a leader at once with a definite `fail`; a recovery's quorum-read sample is refused the same way, so the recovery answers uncertain (`recovery-quorum-currentness-unavailable`) at once. An outage no longer stretches into a queue of deadline waits. A stale-term write replay is still judged by the write fence first.
  - No wire, durable state or effect-ordering change: the contact record is leader-volatile and plans no effect.
- **Rollout**: no protocol or schema change. Mixed members interoperate; the record is local to each leader.
- **Non-claims**:
  - No CheckQuorum step-down: a cut-off leader keeps its role and term and still reports itself as leader to unchallenged probes, so followers that are partitioned from it but not from each other elect a new leader as before, and the old leader steps down only when it hears the new term.
  - The fast path and any other in-process proposer still propose to a cut-off leader; those entries wait for a quorum as before.
  - Reads already pending when contact ends stay pending and are re-probed; the host stops waiting for them.
  - Writes accepted in the election timeout before the leader notices remain uncertain.
  - No pre-vote: a follower that restarts can start an election before it hears the cut-off leader. On the R6 cohort's leader-survivor run the term rose from 4 to 6 and the same leader won again, within the campaign's recovery bound.
  - The cohort majority-stop rerun is the parent's validation task; nothing here is production campaign evidence.
