## Context

The live Raft core (`crates/molten-raft-core`) runs static groups of three or five voters. It already has a storage-fault recovery mode, `ReplicaRejoin::Recovering` (`recover-from-storage-faults`). That mode is for a member whose store reopened repaired or uncertain. It reconciles the member's surviving log against peer reports, and it is entered only from a durable `is_recovery_required` hard-state flag or a store the adapter reports as repaired.

A member whose disk was replaced has none of that: its Raft namespace is simply empty. Before this change the reliability host (`src/reliability/service/setup/launch.rs`) treated an empty namespace as a first start, `plan_live_replica_start` made it a voter at term 0, and it voted and acknowledged at once. The coordination service starts on its own after a disk replacement, so that naive restart was the default path.

Notation: `N` voters, quorum `Q = N/2 + 1` (2 of 3, 3 of 5). `A` is the member whose disk was lost; *old A* is its lost incarnation, and *new A* runs on the empty disk. Both are the same voter id.

## Goals

- `A` rejoins the same membership, from an empty disk, without wiping or reconfiguring any other member, and without any operator step: starting it is the whole procedure.
- Safety holds through the rebuild: Election Safety, Log Matching, Leader Completeness and State Machine Safety, with at most one member's state lost at a time.
- A cohort whose members all start empty (a fresh incarnation, the operator's full-cohort reset) still elects, whatever order its members start in.
- Every decision is a pure transition in `molten-raft-core`; the shell supplies the empty-namespace check, the durable marker and the entropy for round refs.

## Non-goals

- Losing more than one member's state at a time, membership change, Byzantine or torn storage. Torn storage is the storage-fault recovery's job.
- A member restored from a stale backup. It is not empty, so the empty-start entry cannot see it; leader detection is a best-effort backstop (below).

## Declared failure model

| Case | In model | What happens |
| --- | --- | --- |
| One member's disk is replaced (or its Raft namespace wiped) while the others keep their state | yes | The member starts empty, rebuilds on its own, votes again after a fence-term commit |
| Every member starts empty together (fresh cohort, full-cohort reset) | yes | Every report is empty, every member is admitted at once, the cohort elects |
| A member restarts or crashes mid-rebuild | yes | The durable marker resumes the rebuild at its floor phase |
| A second member fails during a rebuild | yes (liveness waits) | Unavailable until it returns in three voters, never unsafe; five voters stay available |
| Two members lose their state at once, or a member is lost while another has never been admitted | no | Safe in the model, but the cohort can stay unavailable; the remedy is a full-cohort reset |
| A member restored from a stale backup | no | Leader detection (`RebuildRequired`) moves it into a rebuild when its leader still holds its acknowledgement; a vote granted before that is not prevented |

## Decisions

### Decision: Every empty start is a rebuild

**Choice:** a member whose Raft namespace holds no durable record or snapshot at start never starts as a voter. Every live start that persists Raft state plans through one port method, `RedbReplicaPort::plan_start`: a namespace holding state takes the recovery path as before; an empty one makes `raft-rebuild-marker-v1(empty-start)` durable before any start effect (the executor's intent fence included) and starts the member in `ReplicaRejoin::Rebuilding` with cause `empty-start` under a fresh round ref. The reliability host (`launch.rs`), the collaboration-scope runtime (`collaborationscope/native/runtime/config/startup.rs`) and the capability-qualification fixture (`control_plane/replica/assembly.rs`) all start through it; the fixture's fresh cohort passes through the fresh-cohort path unchanged.

**Rationale:** an empty member cannot tell a fresh cohort's first start from a replaced disk. Only its peers can, so it asks them before it acts. The operator does nothing beyond starting the service, so the unsafe path no longer exists.

**Alternatives rejected:**
- **An operator `rebuild` command run before the first start** (the first version of this change): the service starts on its own after a disk replacement, so forgetting the command was the default, and `NaiveRestart` shows the result: two leaders in one term. The command is removed.
- **Admitting an empty member at once when its peers are healthy:** it cannot learn that without asking them, which is the floor.

### Decision: A rebuilding member is a non-voting member in three phases

**Choice:** a `ReplicaRejoin::Rebuilding(Rebuild)` variant, separate from `Recovering`, with the protocol in `transition/diskloss/`. The state holds the entry cause, a round ref unique to this process start, and one of two phases:

1. **Floor** (`RebuildPhase::Floor { reports, has_peer_entries }`).
   - The member grants no vote or pre-vote and starts no election. It sends no append, read or snapshot acknowledgement.
   - On every election timeout it sends `RecoveryQuery` to each peer that has not reported. The query carries the round ref and `from_index = u64::MAX`, so a report carries no entries.
   - A `RecoveryReport` under that round ref records the reporter's term, and whether it shows a log entry or snapshot. Reports under any other round ref are ignored.
   - Every message still raises the member's term through the ordinary `observe_higher_term`.
2. **Fenced** (`RebuildPhase::Fenced { fence_term }`).
   - Once **every** other voter has reported and some report showed a log entry or snapshot, the floor is the highest reported term. The member moves to `fence_term = max(floor, current_term) + 1` with no vote, persists that hard state first, and sends `RecoveryQuery` at the fence term to every peer. That is the barrier: peers adopt the fence term through `observe_higher_term`, so a leader of an older term steps down.
   - From then on the member handles `AppendEntries`, `InstallSnapshot` and `ReadProbe` exactly as an ordinary follower. A message of a term below its own is refused by the ordinary term check, so only leaders of the fence term or later are followed.
   - It still grants no vote or pre-vote and starts no election. A timeout sends the barrier query again.
3. **Admission.** When the member's commit index covers an entry whose term is at least the fence term, it becomes `ReplicaRejoin::Voter` in the same step and clears the durable marker.
   - "Covers" means an entry of that term in the log at or below the commit index, or a committed snapshot whose last included term is at least the fence term.
   - From then on it is an ordinary voter.

Vote requests reach a rebuilding member only through `diskloss::refuse_vote`, which hands them to the ordinary handler; it grants only as a voter.

**Rationale:** each phase removes one hazard of the naive restart. The proof sketch below shows why each step is needed and why together they suffice. The phases reuse every ordinary handler; the only new decisions are gates on *which* handler runs, so the follower logic the existing model checks is the logic the rebuild runs.

**Alternatives rejected:**
- **Reusing `Recovering`:**
  - It reconciles a *surviving* log against peer reports and admits once enough reporters agree. An empty member has no log to reconcile.
  - Its reporter count, `N - Q + 1`, is too small for the lost-vote hazard in five voters (next decision).
  - Its copy of committed entries comes from reports, not from a leader. Reports cannot see an entry that a leader of the floor term commits later through old A's delayed acknowledgement.
- **Copying term and vote from a peer:** a vote is per-member, and no peer knows whom old A voted for.

### Decision: The floor comes from every other voter, in three and five voters

**Choice:** the floor needs a post-loss report from each of the `N - 1` other voters: both peers in three voters, all four in five.

**Rationale:**
- **The floor bounds every term old A acted in.** Old A only voted for, or acknowledged, a counterpart whose term was at least that term when the request was sent. Terms never decrease. So that counterpart's report, made after the loss, is at least that term. A report from every peer therefore bounds every term old A voted or acknowledged in, whatever messages are still in flight. Old A's votes for itself need no bound: they can only help old A win, and old A no longer runs.
- **For three voters** this is "both other members": the only set of peers meeting every majority that contains `A`.
- **For five voters** a set meeting every majority that contains `A` needs only `N - Q + 1 = 3` of the 4 peers, and that is **not enough**. A candidate `C` can hold old A's vote for term `t` in its volatile tally while every other peer is still below `t`. If `C` is the peer left out, the floor is below `t`. After the rebuild, new A votes for another candidate in `t`, and `C` can still complete its majority in `t` with old A's vote. Two leaders then hold term `t`. The counterexample needs no message older than the loss to be delivered; `C`'s in-memory tally is enough.
- The `majority-floor` mutant of the TLA+ model finds this with five voters: TLC reports `LeaderCompleteness` at depth 37, as the leader elected with the new vote lacks an entry committed through the old one.

**Cost:** while one peer is unreachable, the rebuild waits in its floor phase. In five voters the other four still form a quorum, so the cohort stays available.

### Decision: Every member answers a term-only query truthfully, rebuilding or not

**Choice:** a member in any rejoin state, `Rebuilding` included, answers a `RecoveryQuery` whose `from_index` is `u64::MAX` with its term, commit index and log extent (`rejoin::report`). A rebuilding member reports "rebuilding, empty" exactly as it is. It does not answer a storage-fault recovery query (any other `from_index`).

**Rationale:**
- **Liveness of a fresh cohort.** If rebuilding members stayed silent, a cohort whose members all start empty would wait on one another forever.
- **No harm to the floor.** A rebuilding member that never was a voter never received old A's vote or acknowledgement, and a report raises the floor only toward safety.
- **No harm to storage-fault recovery.** A `Recovering` peer treats a complete report as evidence of what the reporter holds, and absence as evidence of absence. A rebuilding member's log is partial by construction, so it gives no such report.

### Decision: When no peer holds a log entry, the member is admitted at once

**Choice:** when every other voter has reported and no report shows a log entry or snapshot, the floor phase ends in admission instead of a fence. With a floor of 0 the member keeps its term and vote; otherwise it first moves durably to `max(floor, term) + 1` with no vote, and the hard state precedes the marker clear.

**Rationale (single loss):**
- **No committed entry can be missing.** A committed entry is held by a commit quorum of `Q >= 2`, so by at least one member other than `A`, and a member never loses a committed entry (Leader Completeness: no leader ever lacks it, so no append truncates it). If no peer holds any entry, nothing was ever committed, with or without old A's acknowledgements.
- **Votes stay single.** Every term old A voted for another member in is at most the floor (previous decision). Above the floor new A's vote is fresh. A floor of 0 means no peer ever left term 0, so old A voted for no one else and the member's own term is safe.
- **A fresh cohort elects.** In a cohort whose members all start empty, every report is empty, so every member is admitted as soon as it has heard from every other one. A member that reports after another was admitted and campaigned sees a higher term and is admitted above it; logs are still empty until a leader appends, so no member is fenced unless a leader exists.

**Deadlock freedom (declared failure model):** a member is fenced only after some report showed an entry, so after some leader was elected by a quorum of voters. Those voters stay voters, and the one lost member does not change that, so a quorum of voters remains to elect a fence-term leader whose commit admits every fenced member; a floor phase always completes because every member answers. The model checks this as the invariant `RebuildCanFinish`: whenever a member is fenced, a quorum of members are voters, unless a loss struck while another member was not yet a voter (out of the declared model).

### Decision: Fence above the floor and catch up through a fence-term commit

**Choice:**
- **Fence strictly above the floor.** A leader of the floor term may have been elected with old A's vote, or may still count old A's acknowledgement when it arrives late. Following such a leader and voting after copying its commit index loses entries it commits later with that delayed acknowledgement. A leader of a term above the floor was elected after the loss, without A, and holds every committed entry. The barrier query makes such an election happen in a cohort whose leader is otherwise stable.
- **Catch up until the commit index covers a fence-term entry.** A leader appends its no-op on election (`append_leader_noop`), so this is normally its first commit. Its commit index then covers every entry committed in an earlier term, and those entries lie at lower indices than its own entries.
- **Acknowledgements while fenced count.** Every acknowledgement new A sends from the fence on is of an entry it has already made durable, in a term above every term old A acted in. A commit quorum that includes it is an ordinary Raft commit quorum. The leader needs these acknowledgements to drive catch-up, and the model counts them in every baseline.

**Rationale (proof sketch, single loss, `A` rebuilding):**
1. **Every term old A acted in is at most the floor** (floor decision).
2. **A leader elected while `A` rebuilds holds every entry committed in an earlier term**, including commits that count old A's lost acknowledgement.
   - Its electing majority excludes `A`.
   - Each commit quorum holds `Q - 1` other members with durable copies.
   - `(Q - 1) + Q > N - 1`, so the two sets share a member. That member acknowledged the entry before it voted in the later term: after voting it refuses the older term. So, by Raft's up-to-date argument, the leader holds the entry.
3. **At admission new A holds every entry committed with an old A acknowledgement.**
   - Its log through the covering entry `j` (term `t_j` at least the fence) equals the log of `t_j`'s leader through `j`.
   - That leader was elected while `A` rebuilt, so by step 2 it holds every entry committed before `t_j`, at indices below `j`.
   - By step 1, old A acknowledged only in terms at most the floor, which is below `t_j`.
4. **After admission new A is an ordinary durable voter.**
   - It votes only in terms at or above its current term, which is at or above the fence and so above every term old A voted in.
   - Its up-to-date check is sound because of step 3.
   - The ordinary Raft proof applies from there.

**Alternatives rejected:**
- **Admitting at the leader's commit index without a fence-term commit:** the `vote-before-catch-up` mutant breaks Leader Completeness this way.
- **A self-vote fence at the fence term** (as `Recovering` does): unnecessary, because the fence term is above every term old A voted in, and it would cost the cohort an extra election after admission.

### Decision: The marker is durable, and detection is a backstop

**Choice:**
- **Durable marker.**
  - `ReplicaEffect::PersistRebuildMarker { rebuild }` is the first effect of every start or step that enters a rebuild, and part of the admitting step (after any hard state that step persists).
  - The Redb port appends it as `raft-rebuild-marker-v1`; recovery replay takes the latest record, and a compaction that runs mid-rebuild writes it again after its base.
  - A set marker restarts the member in `Rebuilding` in the floor phase, under a fresh round, with its durable term and log. That takes precedence over the storage-fault flag, because the rebuild re-derives the floor and catches up from a leader rather than trusting local facts.
- **Leader detection (`RebuildRequired`).**
  - A member that acknowledged index `m` to the leader of term `T` holds that entry for as long as it is in term `T`: only that leader sends it entries in `T`, and its log only grows.
  - So when a leader gets a current, non-stale append failure from a follower whose reported last index is below that follower's recorded `match_index`, the follower has lost acknowledged state. The leader stops counting the lost acknowledgement (`match_index` drops) and sends `RebuildRequired { term, leader_id, acknowledged_index, acknowledged_term, … }`.
  - The follower observes the term, then checks the claim against its own log and snapshot. Only if it lacks the entry does it enter `Rebuilding` with cause `detected`. A notice from an older term is ignored.

**Rationale:**
- With the empty-start entry, a replaced disk never needs detection. Detection stays because it still protects one case the empty-start check cannot see: a member restored from a stale backup holds state, so it starts as a voter, and its leader notices the acknowledgements it no longer holds. That case is outside the declared failure model; detection narrows it, it does not close it (a vote granted before the notice is not prevented).
- A member that can prove the claim false holds the entry, so a healthy member is never moved into a rebuild.
- Only acknowledgement evidence is used. A peer's vote for `A` names a term, and `A` adopts that term on receipt, so `A` cannot check a vote claim against anything durable.

**Alternatives rejected:** carrying the marker in hard state (`raft-hard-state-v3`): it changes every `PersistHardState` writer and test for a flag only a rebuild sets.

### Decision: Round refs are unique per process start

**Choice:** the shell draws 32 bytes from the operating-system entropy source (`fabric_time::OperatingSystemEntropySource`) when it starts or resumes a rebuild. It hashes them with the node id into the rebuild's round ref. Queries carry it; reports under any other ref are ignored.

**Rationale:** after a disk loss every deterministic ref repeats, because term and timer sequence restart at their initial values. A report delayed from an earlier rebuild of the same member could then be accepted. That report was made before the loss, so it does not bound old A's terms.

### Decision: Pre-vote

`add-raft-pre-vote` adds a pre-candidate phase, with pre-vote requests that do not raise the receiver's term. It is merged into this branch, and the rebuild meets it as follows:
- A rebuilding member neither grants nor requests a pre-vote. Its timeout runs `diskloss::retry`, never a campaign or a pre-campaign. A pre-vote request goes to `diskloss::refuse_vote` in either phase, which answers through the ordinary pre-vote handler; that handler's eligibility check (`poll::can_vote_in`) refuses every `Rebuilding` member, so the refusal does not depend on the dispatch alone. A pre-vote response reaching a rebuilding member is ignored. Both `diskloss::dispatch` matches are exhaustive over `Message`.
- Entering a rebuild clears any open pre-vote round and any leader contact, and an open round is invalid on a rebuilding member. A reported leader-contact lapse while rebuilding only clears the contact.
- Pre-vote messages are never floor sources and never leader evidence. Only `RecoveryReport` sets the floor, and only appends and snapshots of the member's current term advance catch-up.
- The barrier is a `RecoveryQuery`, not a vote request. Peers adopt its term through the ordinary higher-term observation, so after it they have no leader in the fence term. Their pre-votes for the next term succeed, and leader stickiness does not stop the post-fence election.
- A member admitted fresh, or after catch-up, takes part in pre-votes like any voter.

### Decision: A second failure during the rebuild leaves the cohort unavailable, never unsafe

**Three voters:**
- With one peer down before the floor is complete, the rebuild waits.
- After the fence, a leader of the fence term needs both other members, because `A` does not vote, so the rebuild waits again.
- Either way the cohort has one voting member and is unavailable until the second member returns. It is never unsafe.

**Five voters:**
- One more member down before the floor waits on that member's report. The other four remain a quorum without `A` voting, so the cohort stays available.
- After the fence the remaining three elect a leader, and the rebuild completes.
- A third failure leaves fewer than a quorum, as without the rebuild.

**Two lost disks at once** are out of scope, and so is a storage-fault member whose hard state was lost: that is a second loss.

## Architecture

```text
serve over an empty Raft namespace
  -> RedbReplicaPort::plan_start: marker(empty-start) durable; Rebuilding(Floor, empty-start, fresh round)
     initial effects (unchanged, after the marker): PersistHardState(0), ArmElectionTimer
serve over a namespace with a set marker -> plan_recovery -> Rebuilding(Floor, cause, fresh round)
  timeout  -> term-only RecoveryQuery(round) to unreported peers
  query    -> every member answers with term and log extent (rejoin::report)
  report   -> record term and entries; all N-1 in:
                no peer holds an entry -> [PersistHardState(above floor, no vote)] PersistRebuildMarker(None); Voter
                otherwise              -> PersistHardState(fence, no vote); Fenced; RecoveryQuery(fence) barrier
  append/snapshot of term >= fence -> ordinary follower handlers
  commit covers entry of term >= fence -> PersistRebuildMarker(None); Voter
leader: failed append below match_index -> match_index lowered; RebuildRequired
follower: lacks the acknowledged entry -> PersistRebuildMarker(detected); Rebuilding(Floor, detected)
```

## Formal model

`verification/tla/AspenRaftDiskLoss.tla` extends `AspenRaft.tla`.
- **Empty starts:** with `FreshStart`, every member starts empty and so in its floor phase; the cohort's first election follows the floor exchange. There is no naive path except the `naive-restart` mutant.
- **`DiskLoss`:** every durable variable of one member (in `LossCandidates`) resets and it restarts in its floor phase, while the network keeps every message to and from old A. The ghost histories (`committed`, `applied`) keep what old A did.
- **Phases:** `Floor`, `Fenced`, `Voter`, with the term-only query and report messages; every member answers a query with its term and whether its log is empty; `CompleteFloor` admits at once or fences.
- **Reused unchanged:** every ordinary handler, and every invariant of `AspenRaft.tla`.
- **Added invariants:** `RebuildingNeverLeads`, and `RebuildCanFinish` (deadlock freedom in the declared failure model). The ghost `outOfModel` marks a loss struck while another member was not yet a voter; the safety invariants hold across it, `RebuildCanFinish` does not apply after it.
- **Witness:** `FreshCohortNeverElects` must be violated: a cohort that starts empty reaches a leader.

The runs, their bounds and their results are in `tasks.md` and `docs/raft-tla.md`.

## Test design

- **Core, three and five voters.**
  - Floor: no vote, no acknowledgement, a truthful term-only report, no storage-fault report.
  - Fence needs every peer; the fence term exceeds the floor.
  - Catch-up and admission; no admission at a floor-term commit; restart resumes the floor phase.
  - Fresh cohort: one member alone waits, then every member is admitted at term 0 and the cohort elects; a member admitted above a reported term persists the new term before the marker clears.
  - Detection: entered when the entry is missing, ignored when it is held, ignored when stale; the leader lowers the lost match index.
  - Bounded Hegel properties: after a wipe, and from an all-empty cohort, over drawn schedules with reordering, duplicates and drops, one leader per term, committed entries stable, no vote, election or early acknowledgement while rebuilding, admission from a fence only once caught up; the all-empty cohort then elects and admits every member under a fair suffix.
- **Shell:** the empty start plans the rebuild with the marker first and refuses a non-empty namespace; every restart resumes it under a fresh round; the marker outlives compaction; the codec round-trips `RebuildRequired`.
- **Reliability harness (multi-process):**
  - a follower is stopped, misses a commit, has its Raft namespace wiped and is started plainly: its first durable record is the marker, it records no vote before admission, it fences above the missed commit's term, it votes again after admission (the pair commits with the old leader stopped), it serves the latest value, and no host's term or commit regresses;
  - a cohort whose hosts all start empty, one alone first for several election timeouts, commits, and every host was admitted with no vote before;
  - a host restored from a stale backup is detected and rebuilds without voting.
- **Fails-before-fix:** with the empty-start entry disabled, the wiped-host scenario records a vote with no rebuild; the core properties and scenarios fail with the rebuild gates disabled.

## Risks / Trade-offs

- **A fresh cohort waits for every member** before its first election, and a five-voter fresh start waits on its slowest member. A cohort that never had all members up together cannot start.
- **One extra election per rebuild,** at the fence. Bounded by the election timeout.
- **A rebuild in five voters waits for every peer's report.** An unreachable peer stalls it, not the cohort.
- **The rebuilding member is not ready.** The reliability host reports it `rebuilding` and denies signed readiness until admission, so clients go elsewhere.
- **New wire message.** A member without this change drops `RebuildRequired` as undecodable and counts it.
- **Every durable start pays the floor.** The collaboration-scope runtime and the capability-qualification fixture start through the same `plan_start`, so their fresh cohorts also exchange term-only reports before the first election.

## Open questions

None.
