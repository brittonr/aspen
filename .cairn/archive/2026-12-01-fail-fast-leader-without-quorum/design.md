## Context

- **Core:** `client::handle_proposal` appends at any leader, and `client::handle_read` records a pending read (bounded at `MAX_PENDING_REPLICA_READS` = 128) and sends one `ReadProbe` per peer. Each heartbeat re-probes pending reads within the step's effect bound (`reprobe-pending-raft-reads`). A leader leaves its role only when it sees a higher term; it has no notion of how long ago a quorum answered. Its only clock is its heartbeat timer (`heartbeat_ticks`, below `election_min_ticks` by start admission).
- **Fast path:** the consensus fast path assigns a command its log position before proposing it to Raft, and `ConsensusFastPath.tla`'s `OriginalCommit` requires the Raft log to follow that order. The leader must therefore append every proposal it is handed at its next index.
- **Host:** `Host::serve` handles one public operation at a time. `perform` checks the signed write's term fence, submits the proposal or read, and `wait` applies timer and peer events until the matching outcome or the request deadline (10 s in the cohort). A follower forwards to the leader it observes, or refuses at once with a routing denial when it observes none.
- **R5 evidence:** with the leader as the only survivor, every operation waited out its deadline, one after another; after both followers restarted, recovery did not reach ready within 30 s. With a follower as survivor, operations failed fast and recovery took seconds.

## Decisions

### Decision: Fail fast at the leader (option b), not CheckQuorum step-down (option a)

**Choice:** the core tracks quorum contact and refuses new linearizable reads while it lacks it; the leader keeps its role and term and still appends every proposal. The reliability host refuses writes, reads and setup at such a leader with a definite `fail` before any replica effect (a recovery's sample is refused the same way, so the recovery answers uncertain at once) and stops waiting for operations in flight when contact ends.

**Rationale:**
- **Recovery within a few heartbeats.** The leader keeps its term, so a restarted follower that hears it before its election timer fires rejoins it from the next heartbeat, and its first acknowledgements restore contact: reads are served after one heartbeat round. A follower whose timer fires first (there is no pre-vote) starts an election, which the up-to-date leader can win again; on the R6 cohort's leader-survivor run the term rose from 4 to 6 with the same leader, inside the campaign's recovery bound. A step-down would add an election after the followers return in every case (at least one election timeout, more with split votes), and while cut off the old leader would campaign every election timeout, inflating its term.
- **The same fail-fast result.** A step-down helps a host only because a follower refuses at once; refusing at the leader gives that answer without the election.
- **No change to either formal model.** The only core refusal strengthens the guard of `ReadStart`, which only removes behaviours; no proposal is ever refused, so `ClientRequest` and the fast path's order contract are untouched, and the contact record changes no message. A step-down is a new transition (role Leader to Follower in the same term) that `AspenRaft.tla` reaches only through `Restart`, and it would drop the positions the fast path had already assigned.
- **The reprobe change's evidence stays valid.** `harness::majority` and the VM check's leader-survivor case assert that followers rejoin the surviving leader's term; with a step-down that would no longer hold for outages longer than an election timeout.

**Alternatives rejected:** CheckQuorum step-down (above). A host-only timer without a core fact: the host would need its own clock and a copy of the election bound. Failing pending reads at loss of contact in the core: a new transition (a pending read dropped without completion) the model does not have, and unnecessary once new reads are refused, since the host stops waiting. Refusing proposals in the core and having the fast path mark its order broken on a refusal: more code in two fast-path implementations, and the refused markers and recovered commands would also need re-proposal.

### Decision: The core never refuses a proposal; the host refuses writes before proposing

**Choice:** `client::handle_proposal` is unchanged: a cut-off leader appends at its next index. The reliability host refuses a write at a cut-off leader in `perform`, after `require_write_fence` and just before `handle_event`, so it never proposes it.

**Rationale:** the first version refused proposals in the core. Five-voter `AcknowledgeBeforePersist` seed 12 then fired `CommittedOrderAgreement`, which that version took for a schedule shift and widened the exploration's expectation for. Review showed it was a real violation: the cut-off leader refused op-2, the coordinator had already fast-committed op-2 at position 2, and op-3 took Raft position 2. A sweep with no planted defect over seeds 48..1048 found 44 unsafe runs with the core refusal (three voters steady 7, five steady 30, five fault 7) and 0 without it; production `settle.rs` has the same gap. The core refusal also left refused fast-path markers and recovered commands never proposed again. Without it every proposal appends, so both problems are gone, and the exploration's expectations are those of the base tree. Running the host check after the fence keeps a stale-term replay judged by the fence (`replaycheck`'s `is_denied_resend` counts a pre-effect denial as judged).

### Decision: Contact is counted in the leader's own heartbeats, over one election timeout

**Choice:** `ReplicaState::quorum_contact: Option<QuorumContact { term, heartbeats, acknowledged }>`, maintained by `transition/election/quorum.rs`. `become_leader` opens it with each voter that granted its vote at heartbeat 0; each leader heartbeat adds one; a current-term `AppendResponse`, `ReadAcknowledgement` or `SnapshotResponse` from a peer records that peer at the current count (`quorum::record`, before dispatch). `is_cut_off_leader` holds for a leader whose peers acknowledged within `acknowledgement_window = ceil(election_min_ticks / heartbeat_ticks)` heartbeats, plus itself, fall short of a quorum. Every transition that clears `match_index` or leaves leadership clears the record (including the shell and fast-path simulation resets); a record of another term counts as none.

**Rationale:**
- The heartbeat timer is the leader's logical clock, so the fact is deterministic under replay and needs no wall clock in the core.
- The window is derived from admitted timing: after the minimum election timeout a follower that has not heard from the leader may elect another, so a leader silent that long may already be deposed. An acknowledgement at heartbeat h counts through heartbeat h + window, so contact ends between one election timeout and one heartbeat more after the last quorum answer.
- Any current-term response proves the peer accepts this leader's term; a failed append response counts too. Vote responses count only through `become_leader`.
- The record plans no effect and changes no message, so effect ordering and replay are unchanged; heartbeat steps now change state (the count), which the executor already persists nothing for.

### Decision: Refuse before any replica effect; in-flight operations answer at once in the host

**Choice:**
- Core: after the existing role check, a cut-off leader answers a linearizable read with `ReadOutcome::Retryable` and nothing else. Reads already pending keep their re-probes and complete if a quorum returns.
- Host (`runtime/operation.rs`): `perform` refuses with `protocol::LEADER_WITHOUT_QUORUM` (`fail`, a pre-effect denial) when `is_cut_off_leader` holds; `wait` checks it after every applied event and answers a write `info` (its entry may still commit) and a read `fail` (a read changes no state and was not answered). A replica that stopped leading keeps the existing wait: the new term decides that operation.

**Rationale:** a retryable core outcome maps to an uncertain host answer, which would still count against the history bound; the host knows the refusal precedes every replica effect, so it answers definitely. Recovery and readiness take their quorum-read samples through the same `perform`, so a refused sample ends them at once: recovery answers uncertain with `recovery-quorum-currentness-unavailable`, as it does for any sample that is not answered.

### Decision: Prove it where it failed

**Choice:**
- **Core tests** (`tests/steps/outage.rs`): after the leader commits its no-op and its peers fall silent, a read starts within one election timeout and is refused one heartbeat later, in both group sizes; a cut-off leader still appends a proposal at its next index; a leader exactly a quorum answers through three election timeouts still appends and reads; after refusing more reads than the pending bound, the returning followers' first heartbeat round restores contact, completes the earlier read and serves a new one; a Hegel property over drawn answering subsets checks the contact rule exactly, with reads refused exactly when cut off and proposals always appended.
- **Harness scenario** (`scenarios/survivor.rs`): node A (100 ms tick) leads, the followers (500 ms tick) stop, four clients write and read through A for 12 s (six minimum election timeouts). Node A's first refusal comes within 6 s (three election timeouts, for a loaded host); from then on no operation waits more than 5 s (half its deadline), every later operation is refused with the diagnostic, and only writes sent before it are uncertain. After the restart, recovery and a linearizable read through A answer, in A's original term.
- **Fast-path sweep:** the review's no-defect sweep (seeds 48..1048, three and five voters, steady and fault) as a scratch test on the final code, plus the exploration tests with their planted-defect seeds.

**Rationale:** the core and harness tests fail on the unfixed tree (the harness operations wait out their 10 s deadline; the core starts reads it cannot complete). The sweep is the evidence that the fast path's order contract holds.

## Risks / Trade-offs

- **A slow quorum is a lost quorum.** A leader whose followers answer more slowly than one election timeout refuses reads and host operations until they answer; by then a follower may also have started an election, so the loss of availability is the same one an election would cause.
- **Heartbeat delays lengthen detection.** The count advances only when heartbeat events are applied; a host busy for a long step notices later. The harness allows three election timeouts.
- **In-process proposers are not refused.** The fast path, recovery markers and any other caller of the core still propose to a cut-off leader; their entries wait for a quorum as before.
- **Trace change.** Heartbeat steps now carry a changed state (the count); no frozen fixture records leader state across heartbeats. The suites are the check.

## Open questions

None.
