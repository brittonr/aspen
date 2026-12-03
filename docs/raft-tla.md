# Production Raft model check

`verification/tla/AspenRaft.tla` is a bounded TLA+ design model of Aspen's
production replicated Raft transition function,
`fabric_consistency::raft::apply_replica_event`
(`src/fabric_consistency/raft/transition.rs` and `transition/`). The
`production-raft-model` flake check model-checks it with the pinned TLC
**2.19 / TLA+ 1.7.4**. The check exists only for `x86_64-linux`, so it runs in
`nix flake check` on x86_64 Linux only. It is finite-model evidence
about the design, **not** a proof of the Rust code. The internal crate and
requirement identifiers keep the name `molten`.

r[impl molten.consensus.production_raft_formal_model]

## What is modeled

The general configurations start from the **empty durable state** (`EmptyInit`)
of a fixed static group, three voters (`STATIC_VOTER_COUNT`,
`STATIC_QUORUM_COUNT = 2`) or, in `AspenRaftFive*.cfg`, five (quorum 3): term
0, no vote, empty logs, nobody leading. Nothing about leaders, logs or
commitment is assumed there; every safety property below is a checked
invariant. The rejoin configurations (`Rejoiner` set) instead start from
`RejoinInit`, a state `EmptyInit` reaches: a leader of term 1 that committed its
no-op on every member, each follower, the rejoiner included, holding its
contact.

| Rust transition | Model action | Notes |
| --- | --- | --- |
| `election::handle_timeout` | `Timeout`, `SendRequestVote` | Candidate in the next term, votes for itself; RequestVote carries last index/term. |
| `election::handle_request_vote` | `HandleRequestVote` | Grants only with no or the same vote and an up-to-date log (`candidate_log_is_up_to_date`). |
| `election::handle_vote_response`, `become_leader`, `append_leader_noop` | `HandleVoteResponse` | Leader once `STATIC_QUORUM_COUNT` votes; `nextIndex` = last + 1 before the win appends its current-term no-op (Raft §5.4.2 and §8). A log at its bound (`MaxLogLen`, as for `ClientRequest`) appends none. Entries are terms only, so the no-op is an entry like any other here; the Rust kernel never applies or answers it as a command. |
| `client::handle_proposal` | `ClientRequest` | Leader appends a current-term entry, also while cut off from a quorum (see below). |
| `support::append_effect_for` | `SendAppend` | InstallSnapshot when `nextIndex` is at or below the snapshot boundary, else AppendEntries with `prev_log_term = term_at(...).unwrap_or(0)`. |
| `replication::handle_append_entries`, `merge_entries`, `apply_leader_commit` | `HandleAppendEntries` | Steps down; rejects a mismatched previous entry; truncates the conflicting suffix; an overwrite at or below the commit index is an `Err` (the transition is rejected); commit = min(leader commit, last new index). |
| `replication::handle_append_response`, `highest_quorum_index`, `apply_failed_response` | `HandleAppendResponse` | Monotonic `matchIndex`; commits only **current-term** entries replicated on a quorum; backoff `clamp(conflict_index, 1, next - 1)`. |
| `client::handle_create_snapshot` | `CreateSnapshot` | Compacts through the applied (= committed) index. Compacted entries are absent to `term_at` except the boundary. |
| `snapshot::handle_install`, `handle_response` | `HandleInstallSnapshot`, `HandleSnapshotResponse` | Installs only above the commit index; retains the suffix only when the boundary term matches. |
| `client::handle_read` (Linearizable), `begin_linearizable_read`; `election::handle_heartbeat_timeout` (`reprobe_pending_reads`) | `ReadStart`, `SendReadProbe` | Requires `is_commit_index_current` (current-term commit, or commit at the last log index); `required_index` = commit index. Each leader heartbeat sends a pending current-term read's probe again to every voter that has not acknowledged it, within the step's effect bound; the model's `SendReadProbe` is enabled whenever a read is pending. |
| `read::handle_probe`, `handle_acknowledgement` | `HandleReadProbe`, `HandleReadAck` | Follower acknowledges in its term; the read completes `Current` at `required_index` after a same-term quorum. |
| `observe_higher_term` | every receipt | A higher term resets role, vote, leader and pending reads before dispatch. |
| durable replay (`live_process` restart) | `Restart` | Term, vote, log, snapshot and commit survive; every volatile field resets. |
| `election::handle_timeout` → `poll::begin` (`PreVote = TRUE`) | `Timeout`, `SendPreVote` | The timeout opens a pre-vote round for the next term (`preVotes`), as a follower with no contact; term and vote unchanged. With `PreVote = FALSE` `Timeout` is the earlier election start. r[impl molten.consensus.raft_pre_vote] |
| `poll::handle_request` | `HandlePreVote` | Refuses a term the voter could not vote in, as `HandleRequestVote` judges it: one below its `currentTerm`, or its `currentTerm` with `votedFor` another candidate. Otherwise grants on an up-to-date log unless the voter holds a fresh leader: a follower whose `contact` is another server, or a leader with quorum contact (outside the rejoin scenario the model has no clock and lets a leader be cut off or not). Changes no state. |
| `poll::handle_response`, `election::begin_campaign` | `HandlePreVoteResponse`, `BeginElection` | Counts a grant toward the open round of that term; a quorum, self included, starts the real election. The model counts grants by round term, a superset of the code's round-ref check. |
| `poll::observe_leader_contact`, `ReplicaEvent::LeaderContactLapsed` | `StepDown` (sets `contact`), `LapseContact` | Current-term `AppendEntries`, `InstallSnapshot` and `ReadProbe` set contact; timeouts, term changes, granted votes, restarts and lapses clear it. r[impl molten.consensus.raft_leader_stickiness] |

The network is a set of messages that may be **lost** (`DropMessage`),
**delayed** across any number of local steps, **duplicated** (`Duplicates`),
and, with two messages in flight, **reordered**. An `Err` from the Rust handler
rejects the whole transition, so such a receipt is disabled (the message can
only be dropped).

The model stores that set canonically, so that warpspec (below) can compile
it: `messages.slot[a][b]` holds the messages from `a` to `b` as integer codes in
strictly decreasing order, then `0`, and `messages.count` their number. A code
packs a message's type and every field but its source and destination
(`Encode`, `Decode*`); no other field holds a server, so each set of messages
has exactly one slot state, and permuting the servers permutes the slot state
as it permutes the set, which keeps `SYMMETRY` exact. `Send` (refused when the
message is in flight or `MaxInFlight` are), `Put` (a response already in flight
is not added twice, and one past the bound is lost) and `Base` (consume or keep
the received message) keep their set meaning; `TypeOK` checks the canonical
form and the count, and a field outside its digit fails an `Assert`. A receipt
walks the receiver's inbox (`InboxLast`), one entry per in-flight message.

The encoding covers both modules: one type table in `AspenRaft.tla` holds the
ten base types and the disk-loss model's recovery query `RQ` and report `RR`,
which only `AspenRaftDiskLoss.tla` sends and receives. Its `NextDL` drops and
receives through the same inbox walk, with `DropMessage(a, b, i)` and
`ReceiveDL(c, a, b, keep)`. Two unused types change no base state: codes are
still a bijective image of message sets (`AspenRaft.cfg` re-checked below).

r[impl molten.consensus.raft_models_warpspec_cross_check]

## Checked invariants

| Invariant | Statement |
| --- | --- |
| `ElectionSafety` | No two servers lead the same term at the same time. |
| `LogMatching` | Logs that agree at an index agree on the whole prefix through it. |
| `LeaderCompleteness` | Every entry committed in a term no later than a leader's term is in that leader's log at the same index (history-based ghost `committed`). |
| `StateMachineSafety` | No two state machines (across servers, restarts, snapshot restores and time) are handed different entries at one index (ghost `applied`). |
| `ReadIndexLinearizable` | A completed ReadIndex read observes every index committed anywhere before the read started. |
| `RejoinKeepsTerm` | In the rejoin scenario (a `Rejoiner`), no server's term rises above the held leader's term 1. |
| `PreVoteOffIsInert` | With `PreVote = FALSE`, no pre-vote round, contact or pre-vote message ever exists. |
| `CommitWithinLog`, `TypeOK` | Structural (`validate_replica_state`). |

## Configurations and seeded bugs

Each mutant removes exactly **one** guard of the Rust transition function
(`Mutation` constant) or the quorum size, at the **same bounds** as a baseline
that passes exhaustively, so a passing baseline is not vacuous. Every config
allows one entry per message. The general configs (`Rejoiner = Nil`) use three
servers, or five in `AspenRaftFive*.cfg`, with symmetry reduction over servers
and start from `EmptyInit`. The rejoin configs (`AspenRaftPreVoteRejoin*.cfg`,
`AspenRaftRejoinWithout*.cfg`) use three voters, or five in
`AspenRaftPreVoteRejoinFive.cfg`, with no symmetry (the rejoiner is a
distinguished server) and start from `RejoinInit`.

| Config | Bounds | Expected |
| --- | --- | --- |
| `AspenRaft.cfg` | 4 terms, log length 1, 1 message in flight, restarts, duplicates | pass (exhaustive) |
| `AspenRaftCommitPreviousTerm.cfg` | as above; `highest_quorum_index` without the current-term check | `LeaderCompleteness` violated (Raft §5.4.2 / Figure 8) |
| `AspenRaftVoteWithoutUpToDate.cfg` | as above; vote granted without `candidate_log_is_up_to_date` | `LeaderCompleteness` violated |
| `AspenRaftReplication.cfg` | 3 terms, log length 2, 1 in flight, restarts, duplicates | pass (exhaustive) |
| `AspenRaftAppendWithoutPrevMatch.cfg` | as above; AppendEntries accepted without comparing the previous entry's term | `LogMatching` violated (needs three terms) |
| `AspenRaftReads.cfg` | 2 terms, log length 2, 1 in flight, 1 read, restarts, duplicates | pass (exhaustive) |
| `AspenRaftReadWithoutCurrentCommit.cfg` | as above; read without `is_commit_index_current` | `ReadIndexLinearizable` violated |
| `AspenRaftMinorityQuorum.cfg` | as above; `STATIC_QUORUM_COUNT = 1` | `ElectionSafety` violated |
| `AspenRaftReordering.cfg` | 2 terms, log length 1, **2** in flight, 1 read, restarts, duplicates | pass (exhaustive) |
| `AspenRaftPreVote.cfg` | pre-vote on, 3 terms, log length 1, 1 in flight, restarts, duplicates | pass (exhaustive) |
| `AspenRaftPreVoteRejoin.cfg` | rejoin scenario, 3 voters (s3 rejoins), 3 terms, log length 2, 2 in flight, restarts, duplicates, no symmetry | pass (exhaustive) |
| `AspenRaftPreVoteRejoinFive.cfg` | rejoin scenario, 5 voters (s5 rejoins), 2 terms, log length 1, 1 in flight, restarts, no duplicates, no symmetry | pass (exhaustive) |
| `AspenRaftRejoinWithoutStickiness.cfg` | as the 3-voter rejoin; pre-votes granted on the log alone | `RejoinKeepsTerm` violated |
| `AspenRaftRejoinWithoutPreVote.cfg` | as the 3-voter rejoin with `PreVote = FALSE` (the code before this change) | `RejoinKeepsTerm` violated |
| `AspenRaftPreVoteRejoinFiveFull.cfg` | as the 5-voter rejoin at the 3-voter rejoin bounds: 3 terms, log length 2, 2 in flight, duplicates | warpspec only, not in the TLC campaign (see [warpspec](#warpspec-cross-check)) |

Every configuration above the pre-vote rows sets `PreVote = FALSE` and checks
`PreVoteOffIsInert`, at the bounds it had before pre-vote; the next section
explains why its result covers the code with pre-vote.

`RaftReadIndexWindow.tla` is the frozen trace-mapping observation window used
by the live-trace diagnostic ([`r[molten.testing.live_raft_trace.model]`](../.cairn/specs/live-raft-read-trace/spec.md));
its bytes are pinned by archived evidence and are unchanged.
Its `Init` starts after a leader change and assumes the new leader holds every
acknowledged write, which is Leader Completeness. `AspenRaft.tla` checks
`LeaderCompleteness` and `ReadIndexLinearizable` from the empty state, at the
bounds listed here, rather than assuming them; the window model itself runs in
the same check.

`read::handle_probe` rejects a probe whose required index is beyond the
follower's log. The model does not encode that rejection as a guard: an `Err`
loses the probe, which the lossy network already allows, so the checked
behaviours cover the code both with and without that check.

A leader cut off from a quorum (`election::quorum::is_cut_off_leader`: no
quorum acknowledged its term within one minimum election timeout of its own
heartbeats) refuses a linearizable `client::handle_read` as retryable, with no
other effect. The model has no clock, so it leaves `ReadStart` without that
guard: a stronger guard in the code only removes behaviours, and the refusal
itself is a stutter step. A cut-off leader never refuses a proposal:
`client::handle_proposal` appends at the next index exactly as `ClientRequest`
does. The consensus fast path depends on that, because it assigns a command
its log position before proposing it and `ConsensusFastPath.tla`'s
`OriginalCommit` requires the Raft log to follow that order; a refused
proposal would hand the position to a later command. So the argument holds for
both `AspenRaft.tla` and the fast-path model. The reliability host refuses
writes at a cut-off leader before it proposes them. The contact record
(`ReplicaState::quorum_contact`) is leader-volatile, only the read refusal (and
the reliability host's same check) reads it, and it changes no message, so
neither model needs a new variable or action for it. There is no CheckQuorum
step-down; a cut-off leader keeps its role and term.

### Pre-vote and the earlier results

Pre-vote and leader stickiness only restrict when a server may become a
candidate; their messages change no term, vote or log. In `AspenRaft.tla` every
behaviour with `PreVote = TRUE` therefore projects, by forgetting `preVotes`,
`contact` and the `PV`/`PVR` messages, onto a behaviour with `PreVote = FALSE`:

- `HandlePreVote`, `LapseContact` and `SendPreVote` change none of the other
  variables except `messages`, and only by `PV`/`PVR` messages, so they project
  to stutters. A pre-vote message taking network capacity can only disable
  another send, which removes behaviours.
- A `Timeout` that opens a round changes nothing else at a follower. At a
  candidate it also makes it a follower with no votes, exactly `Restart`'s
  effect on a candidate (its leader state and pending read are already clear),
  so it projects to `Restart` in the configurations with restarts. In
  `AspenRaftFive.cfg` (no restarts) a candidate that gives up its candidacy has
  no counterpart, so its result covers the pre-vote behaviours in which no
  candidate times out again before its election ends.
- `HandlePreVoteResponse` either stutters (outside the projection) or runs
  `BeginElection`, which is the earlier `Timeout`, with the same `role # Leader`
  and `MaxTerm` guards.
- The rejoin scenario's quiet guards only disable actions, and setting or
  clearing `contact` in `StepDown`, `ObserveOnly` and `Restart` touches no
  other variable.

The projection was checked by reading every action of the model, not
mechanically. The safety invariants read none of the pre-vote variables, so
every safety result at `PreVote = FALSE` holds for the projected pre-vote
behaviours at the same bounds. `PreVoteOffIsInert` checks the other direction
mechanically: with `PreVote = FALSE` the pre-vote state never moves, so those
runs explore exactly the earlier state graph (the same state counts as before
this change). Running the general configurations with pre-vote on would only
re-explore the projected behaviours through a larger graph. `AspenRaftPreVote.cfg`
still checks the safety invariants with pre-vote on from the empty state, and
the rejoin configurations carry the pre-vote-specific property.

## Running

```sh
nix build .#checks.x86_64-linux.production-raft-model --no-link --print-out-paths -L
```

`nix/production-raft-model.nix` first runs the synthetic reader tests in
`verification/tla/raft-campaign.test.mjs`, then `raft-campaign.mjs`, which runs
TLC on every configuration (baselines with all build cores, mutants with one
worker so the first reported violation is deterministic), parses each transcript
with the fast-path campaign's TLC reader, and fails closed unless every baseline
exhausts its graph without a violation and every mutant reports exactly its
expected invariant with a multi-state trace. The output holds `campaign.json`
(arguments, durations, state counts and verdicts), the model and configs, and
each run's raw stdout/stderr. TLC's state store is scratch, never evidence.

## Results

Observed on 2026-11-26 by building the check on an x86_64 Linux builder, with
the leader no-op in `HandleVoteResponse` (TLC 2.19, 596 s of campaign time in
total):

| Run | Workers | Generated | Distinct | Verdict |
| --- | --- | --- | --- | --- |
| `AspenRaft.cfg` | all cores | 11,442,835 | 1,384,693 | pass, empty queue, depth 41 (29 s) |
| `AspenRaftCommitPreviousTerm.cfg` | 1 | 12,596,149 | 1,674,829 | `LeaderCompleteness`, 27-state trace (230 s) |
| `AspenRaftVoteWithoutUpToDate.cfg` | 1 | 64,327 | 14,225 | `LeaderCompleteness`, 12-state trace |
| `AspenRaftReplication.cfg` | all cores | 40,094,877 | 4,833,758 | pass, empty queue, depth 51 (68 s) |
| `AspenRaftAppendWithoutPrevMatch.cfg` | 1 | 473,390 | 93,064 | `LogMatching`, 16-state trace |
| `AspenRaftReads.cfg` | all cores | 19,511,210 | 2,391,041 | pass, empty queue, depth 50 (40 s) |
| `AspenRaftReadWithoutCurrentCommit.cfg` | 1 | 405,378 | 80,223 | `ReadIndexLinearizable`, 16-state trace |
| `AspenRaftMinorityQuorum.cfg` | 1 | 3,841 | 970 | `ElectionSafety`, 9-state trace |
| `AspenRaftReordering.cfg` | all cores | 64,014,912 | 6,085,625 | pass, empty queue, depth 42 (197 s) |
| `RaftReadIndexWindow.cfg` | all cores | 81 | 69 | pass, empty queue |

Observed on 2026-12-02 with pre-vote in the model (`add-raft-pre-vote`), by
`anix build -L .#checks.x86_64-linux.production-raft-model` on leviathan (TLC
2.19, 256 workers for baselines). Every earlier configuration runs with
`PreVote = FALSE` and reaches exactly the distinct-state counts above, and each
mutant fails the same invariant with the same trace length; generated counts
differ from the 2026-11-26 run (for example 13,434,718 for `AspenRaft.cfg`,
4,701 for `AspenRaftMinorityQuorum.cfg`). `AspenRaftFive.cfg`: 37,998,235
generated, 6,174,615 distinct, pass (273 s); `AspenRaftFiveMinorityQuorum.cfg`:
`ElectionSafety`, 9-state trace. The pre-vote runs, re-checked after
`HandlePreVote` gained the vote-eligibility guard (refuse a term below the
voter's, or its own term after a vote for another candidate), which shrinks
only `AspenRaftPreVote.cfg` (from 13,346,744 generated and 1,243,778 distinct,
depth 52); the rejoin runs reach the same counts:

| Run | Workers | Generated | Distinct | Verdict |
| --- | --- | --- | --- | --- |
| `AspenRaftPreVote.cfg` | 256 | 12,776,876 | 1,188,555 | pass, empty queue, depth 55 (26 s) |
| `AspenRaftPreVoteRejoin.cfg` | 256 | 1,545,869 | 144,672 | pass, empty queue, depth 25 (10 s) |
| `AspenRaftPreVoteRejoinFive.cfg` | 256 | 10,641 | 1,376 | pass, empty queue, depth 12 (3 s) |
| `AspenRaftRejoinWithoutStickiness.cfg` | 1 | 1,629 | 456 | `RejoinKeepsTerm`, 5-state trace |
| `AspenRaftRejoinWithoutPreVote.cfg` | 1 | 7 | 7 | `RejoinKeepsTerm`, 2-state trace |

The five-voter rejoin run first used the three-voter bounds (3 terms, log
length 2, 2 in flight, duplicates); it had not finished after 25 minutes
(24.3 million distinct states, 7 million queued), so it uses the smaller bounds
listed above. warpspec checks those bounds (`AspenRaftPreVoteRejoinFiveFull.cfg`,
below).

Mutant counts are the prefix explored up to the first violation. The
previous-term mutant needs all four terms: two competing leaders each append
at index 1 (with the no-op, their election entries), the earlier entry is
re-replicated and counted as committed by a later leader whose log bound
leaves no room for its own no-op, and the holder of the newer conflicting
entry is then elected without it. Every mutant is still caught with the no-op
in place. No baseline found a counterexample in the current transition
function at these bounds.

TLC's reported depth depends on its worker count: with several workers it is
the longest path its parallel search happened to take, not the BFS depth. With
one worker `AspenRaft.cfg` reports depth 39 (41 above), `AspenRaftReplication.cfg`
50, `AspenRaftReads.cfg` 48, `AspenRaftReordering.cfg` 40,
`AspenRaftPreVote.cfg` 47, `AspenRaftPreVoteRejoin.cfg` 23 and
`AspenRaftPreVoteRejoinFive.cfg` 10, before and after the slot encoding of the
network; distinct counts do not depend on it.

## Empty starts, disk loss and rebuild

r[impl molten.consensus.disk_loss_rebuild_model]

`verification/tla/AspenRaftDiskLoss.tla` extends `AspenRaft.tla`. With
`FreshStart`, every member starts empty and therefore in the floor phase of
`molten-raft-core`'s `transition::diskloss`: there is no naive empty start except
the `naive-restart` mutant. One member in `LossCandidates` may lose every durable
byte at any time (`DiskLoss`) and restarts empty, so in its floor phase again. The
network keeps every message to and from its lost incarnation, and the ghosts keep
what that incarnation committed and applied.

| Phase | Model | Rust |
| --- | --- | --- |
| Floor | grants no vote or pre-vote, opens no pre-vote round, acknowledges nothing; `SendRecoveryQuery`, `HandleRecoveryReport` until every other voter reported in the current round | `diskloss::dispatch` (floor), `diskloss::fence::observe_report` |
| Round refs | each loss or restart of a rebuilding member starts a fresh round: every query from it and report to it still in flight turns stale (`Staled`), queries carry `mstale = FALSE`, reports echo the query's, and a stale report is observed only for its term | `begin_rebuild` (a ref unique to the process start), `rebuild.round_ref != round_ref` in `observe_report` |
| Answers | every member, in every phase, answers a query with its term, whether it holds a log entry past its snapshot boundary (`mhasEntries`) and whether it holds a snapshot (`mhasSnapshot`) (`HandleRecoveryQuery`) | `diskloss::fence::answer`, `rejoin::report` |
| Fresh admission | `CompleteFloor` when no counted report shows an entry or a snapshot: a voter in its own term when the floor is 0, else at `max(floor, term) + 1` with no vote | `diskloss::fence::admit_fresh`, `has_peer_entries` |
| Fence | `CompleteFloor` otherwise: durable term `max(floor, term) + 1`, no vote | `diskloss::fence::lift_above_floor` |
| Catch-up | ordinary `HandleAppendEntries`, `HandleInstallSnapshot`, `HandleReadProbe`; votes refused (`RefuseVote`), pre-votes refused (`RefusePreVote`) and pre-vote responses ignored (`IgnorePreVoteResponse`), neither observing a term; no `Timeout` | `diskloss::dispatch` (fenced), `diskloss::refuse_vote`, `poll::can_vote_in` |
| Admission | `Admit` once an entry of a term at or above the fence is committed | `diskloss::admit_if_caught_up`, `is_rebuild_caught_up` |
| Restart | `RestartDL` returns an unfinished rebuild to the floor phase | durable `raft-rebuild-marker-v1` replay |

Every invariant above stays checked, plus `RebuildingNeverLeads` and
`RebuildCanFinish`, the deadlock-freedom invariant: whenever a member is
fenced, a quorum of members are voters, so a fence-term leader can be elected
and admit it; a floor phase always completes because every member answers. It
applies within the declared failure model, which the ghost `outOfModel` tracks:
a loss that strikes while another member is not yet a voter (two members
lacking settled state) is outside it, and only the safety invariants are
checked after it. `FreshCohortNeverElects` is a reachability witness that TLC
must violate: a cohort whose members all start empty elects a leader.
`SnapshotOnlyReportNeverCounted` is another, tracked only with
`WitnessSnapshotOnly`: a peer whose log is compacted into its snapshot
(`Len(log) = snapIdx > 0`; the model keeps compacted entries in `log` as
`1..snapIdx`) answers a floor member's current-round query, and the member
counts the report as not empty. The leader detection backstop
(`RebuildRequired`) is not modeled.

r[impl molten.consensus.disk_loss_model_report_fidelity]

| Config | Bounds | Expected | In the campaign |
| --- | --- | --- | --- |
| `AspenRaftDiskLoss.cfg` | 3 voters starting empty, 3 terms, log length 1, 1 in flight, restarts, one disk loss of any member | pass (exhaustive) | yes |
| `AspenRaftDiskLossFull.cfg` | as above at log length 2 | pass (exhaustive) | no: TLC on the Spark and warpspec |
| `AspenRaftDiskLossFourTerms.cfg` | as `AspenRaftDiskLossFull.cfg` with 4 terms | exhaustive pass not yet recorded (warpspec run pending) | no: warpspec only |
| `AspenRaftDiskLossFreshCohort.cfg` | 3 voters starting empty, 3 terms, log length 2, restarts, no disk loss | `FreshCohortNeverElects` violated (witness) | yes |
| `AspenRaftDiskLossSnapshotOnlyReport.cfg` | 3 voters from settled voters, 2 terms, log length 1, no restarts, one disk loss of any member | `SnapshotOnlyReportNeverCounted` violated (witness) | yes |
| `AspenRaftDiskLossNaiveRestart.cfg` | 3 voters from settled voters, 3 terms, log length 2, restarts; an empty member starts as a voter | `ElectionSafety` violated | yes |
| `AspenRaftDiskLossVoteBeforeCatchUp.cfg` | as above; admitted at the fence | `LeaderCompleteness` violated | yes |
| `AspenRaftDiskLossFive.cfg` | 5 voters from settled voters, 2 terms, log length 1, 1 in flight, no restarts, one disk loss of `s1`, symmetry over the other four | exhaustive pass not yet recorded (warpspec run pending) | no: warpspec only |
| `AspenRaftDiskLossFiveMajorityFloor.cfg` | as above; floor from `N - Q + 1 = 3` reports | `ElectionSafety` violated | no |
| `AspenRaftDiskLossPreVote.cfg` | pre-vote on: 3 voters starting empty, 3 terms, log length 1, 1 in flight, restarts, one disk loss of any member | pass (exhaustive) | yes |
| `AspenRaftDiskLossPreVoteFreshCohort.cfg` | as above, no disk loss | `FreshCohortNeverElects` violated (witness) | yes |

Every configuration but the two pre-vote ones sets `PreVote = FALSE` and
`Rejoiner = Nil`, and checks `PreVoteOffIsInert`.

The mutants start from settled voters (`FreshStart = FALSE`) so that the
one-worker search reaches the loss quickly; the baseline covers empty starts.
The majority-floor mutant is why the floor needs every other voter: a
candidate outside three reporters can hold the lost incarnation's vote while
the reporters are below its term.

**What the campaign bound reaches.** The campaign's baseline,
`AspenRaftDiskLoss.cfg`, keeps three terms and runs at log length 1, so that
it fits the 40-minute run limit with the slot encoding and the fidelity states
(below). At that bound TLC still reaches every member's floor, both floor
outcomes (fresh admission and the fence), refused votes and stale reports after
a restart or a loss, admission after a fence, and deadlock freedom
(`RebuildCanFinish`). It does not reach a fenced member catching up over an
entry committed before the loss: that needs the earlier entry and a fence-term
entry above it, so two indices. Two scratch action properties, not part of the
model, checked this: "no fenced member is ever admitted" is violated at log
length 1 (a 44-state trace in which the fence-term leader's no-op at index 1
admits the member), and "no fenced member is admitted after an entry of a term
below its fence was committed" holds on the whole log-1 graph (30,613,555
states generated) and is violated at log length 2. That catch-up, with every
safety invariant across it, is checked exhaustively only by
`AspenRaftDiskLossFull.cfg` (three terms, log length 2) and
`AspenRaftDiskLossFourTerms.cfg`, recorded below; in the campaign, the
`vote-before-catch-up` mutant (log length 2) still shows that admission must
wait for it.

**Five voters.** What is model-checked for five voters is only the
majority-floor counterexample: with the floor taken from three of four peers,
TLC finds two leaders in one term. The five-voter rebuild itself is **not**
exhaustively model-checked: the baseline does not finish inside the campaign's
40-minute run limit, and fixing the lost member to `s1` with symmetry over the
other four does not shrink the orbit count enough (a full symmetry over five
already identifies which member is lost). Neither five-voter run is in the
campaign; the evidence for five voters is the recorded mutant run below, the
bounded Hegel properties of `molten-raft-core` (`hegel_five_voter_*`) and the
argument in the Cairn design (`recover-single-member-disk-loss`).

Observed on 2026-12-02 on leviathan (TLC 2.19), with the model as committed,
each run in a scratch copy of `verification/tla`
(`tlc -workers W -config C AspenRaftDiskLoss.tla`):

| Run | Workers | Generated | Distinct | Verdict |
| --- | --- | --- | --- | --- |
| `AspenRaftDiskLoss.cfg` (3 terms, campaign bound) | 64 | 322,007,438 | 43,435,073 | pass, empty queue, depth 92 (19 min 31 s) |
| `AspenRaftDiskLossFreshCohort.cfg` | 1 | 12,968 | 3,349 | `FreshCohortNeverElects` violated: the empty cohort elects (2 s) |
| `AspenRaftDiskLossNaiveRestart.cfg` | 1 | 23,921 | 5,438 | `ElectionSafety` violated (5 s) |
| `AspenRaftDiskLossVoteBeforeCatchUp.cfg` | 1 | 8,363,107 | 1,408,718 | `LeaderCompleteness` violated, depth 21 (252 s) |
| `AspenRaftDiskLossFiveMajorityFloor.cfg` | 64 | 31,796,089 | 8,723,527 | `ElectionSafety` violated, depth 31 (3 min 58 s) |
| `AspenRaftDiskLossFiveMajorityFloor.cfg` | 1 | — | 1,785,646 after 13 min | stopped: at about 150,000 distinct states a minute the violation's 8.7 M states need about an hour, past the run limit |
| `AspenRaftDiskLossFive.cfg` | 64 | 515,679,848 | 118,810,876 | not exhaustive: 40-minute limit hit at depth 41 with 16,126,005 states queued |

### Pre-vote and the disk-loss results

The projection of [Pre-vote and the earlier results](#pre-vote-and-the-earlier-results)
carries the disk-loss results at `PreVote = FALSE` over to the code with
pre-vote, at the same bounds. Forgetting `preVotes`, `contact` and the
`PV`/`PVR` messages maps every `AspenRaftDiskLoss.tla` behaviour with
`PreVote = TRUE` onto one with `PreVote = FALSE`:

- The protocol actions project exactly as in `AspenRaft.tla`; a rebuilding
  member runs none of `Timeout`, `SendPreVote` or `BeginElection` (it never
  holds a round), and `RestartDL` of a voter is `Restart` with the rebuild
  variables unchanged, so a `Timeout` that abandons a candidacy still projects
  to a restart in the three-voter configurations, which allow restarts.
- `RefusePreVote` and `IgnorePreVoteResponse` change nothing but `PV`/`PVR`
  messages, so they project to stutters.
- `DiskLoss`, `CompleteFloor`, `Admit`, `SendRecoveryQuery`,
  `HandleRecoveryQuery`, `HandleRecoveryReport`, `RefuseVote` and `Ignore` read
  no pre-vote variable; `DiskLoss` and the higher-term observation clear them,
  which the projection forgets.

The safety invariants, `RebuildingNeverLeads` and `RebuildCanFinish` read no
pre-vote variable, so they hold for the projected behaviours. The five-voter
configurations run without restarts, so, as for `AspenRaftFive.cfg`, their
results cover the pre-vote behaviours in which no candidate times out before
its election ends. `FreshCohortNeverElects` is a reachability witness, which
projection does not carry: `AspenRaftDiskLossPreVoteFreshCohort.cfg` shows the
empty cohort still elects with pre-vote on (each member's floor completes, then
a quorum of pre-votes starts the election). `AspenRaftDiskLossPreVote.cfg`
checks the rebuild with pre-vote on directly, at log length 1, the length that
fits the campaign's run limit.

## warpspec cross-check

[warpspec](https://github.com/praveenperera/warpspec) compiles a spec and its
TLC config to bit-packed Rust and runs a breadth-first search on CPU threads or
an NVIDIA GPU. It is a second checker, run by hand and cross-validated against
TLC on the configurations below; it is not part of the flake check, and TLC
remains the campaign's checker.

Pinned commit `8d28b08210cfbe3cef951aea79bd06a4b34c505b`, run on the DGX Spark
`spark-e442` (aarch64, 20 cores, NVIDIA GB10, compute capability 12.1, driver
580.173.02, CUDA 13.0 toolkit from nixpkgs for `ptxas` and libdevice):

```sh
git clone https://github.com/praveenperera/warpspec && cd warpspec
git checkout 8d28b08210cfbe3cef951aea79bd06a4b34c505b
cargo build --release -p warpspec -p tla-gpu-gen   # Rust stable and gcc on PATH
cargo xtask build install-oxide                     # cargo-oxide at its pin, Rust 1.99.1
export CUDA_HOME=$(nix build --impure --print-out-paths nixpkgs#cudaPackages_13_0.cuda_nvcc.out)  # NIXPKGS_ALLOW_UNFREE=1
export LIBCLANG_PATH=$(nix build --print-out-paths nixpkgs#llvmPackages_21.libclang.lib)/lib
export CUDA_OXIDE_LIBDEVICE=$CUDA_HOME/nvvm/libdevice/libdevice.10.bc
export LD_LIBRARY_PATH=/run/opengl-driver/lib
cargo xtask build env --check
warpspec check --cpu specs/ewd998/EWD998.tla specs/ewd998/EWD998_N3_safety.cfg
warpspec check --gpu specs/ewd998/EWD998.tla specs/ewd998/EWD998_N3_safety.cfg
```

Both smoke runs report 11,238,019 generated, 1,520,618 distinct, depth 59; the
GPU run builds `sm_121` PTX for the GB10 itself. A configuration here runs as

```sh
cd verification/tla
warpspec check --cpu --json --threads 4 AspenRaft.tla AspenRaftReordering.cfg
warpspec check --gpu --json --no-trace --slots 2^28 AspenRaft.tla AspenRaftPreVoteRejoinFiveFull.cfg
```

warpspec refuses to emit more than 16 MB of Rust, past which rustc takes too
long. Over the earlier set of message records it generated 52 MB for
`AspenRaft.cfg` (4,380 slots: each `\E m \in messages` unrolled once per
possible record) and could not lower the rejoin configurations at all (their
`Init` gives `log` a fixed length). With the slot encoding, typed ghost
variables in `TypeOK`, and receipts that walk an inbox (one loop per receiver
when the inbox and keep flag span more than 8 values), every configuration
fits:

| Config | Generated Rust |
| --- | --- |
| `AspenRaft.cfg`, `AspenRaftCommitPreviousTerm.cfg`, `AspenRaftVoteWithoutUpToDate.cfg` | 3.4 to 3.5 MB |
| `AspenRaftReplication.cfg`, `AspenRaftAppendWithoutPrevMatch.cfg`, `AspenRaftPreVote.cfg` | 3.6 to 3.9 MB |
| `AspenRaftReads.cfg`, `AspenRaftReadWithoutCurrentCommit.cfg`, `AspenRaftMinorityQuorum.cfg`, `AspenRaftRejoinWithoutPreVote.cfg` | 4.4 MB |
| `AspenRaftReordering.cfg`, `AspenRaftPreVoteRejoin.cfg`, `AspenRaftRejoinWithoutStickiness.cfg` | 4.9 to 5.0 MB |
| `AspenRaftFive.cfg`, `AspenRaftFiveMinorityQuorum.cfg`, `AspenRaftPreVoteRejoinFive.cfg` | 8.1 to 8.3 MB |
| `AspenRaftPreVoteRejoinFiveFull.cfg` | 8.8 MB |

A CPU runner compiles in about 3 minutes for the three-voter models and 13 to
15 minutes for the five-voter ones, on one core.

Observed on 2026-12-02 on the Spark. TLC 2.19 ran every configuration with one
worker on the model before the slot encoding (`26511ef20`) and after it, and
warpspec ran it on the CPU (4 threads). TLC before and after agree exactly on
generated and distinct states, depth, violated invariant and trace length, and
warpspec agrees with both:

| Config | Generated | Distinct | Verdict (TLC before = TLC after = warpspec CPU) |
| --- | --- | --- | --- |
| `AspenRaft.cfg` | 13,434,718 | 1,384,693 | pass, depth 39 |
| `AspenRaftReplication.cfg` | 44,642,315 | 4,833,758 | pass, depth 50 |
| `AspenRaftReads.cfg` | 20,836,946 | 2,391,041 | pass, depth 48 |
| `AspenRaftReordering.cfg` | 66,493,694 | 6,085,625 | pass, depth 40 |
| `AspenRaftPreVote.cfg` | 12,776,876 | 1,188,555 | pass, depth 47 |
| `AspenRaftPreVoteRejoin.cfg` | 1,545,869 | 144,672 | pass, depth 23 |
| `AspenRaftPreVoteRejoinFive.cfg` | 10,641 | 1,376 | pass, depth 10 |
| `AspenRaftFive.cfg` | 37,998,235 | 6,174,615 | warpspec pass, depth 55; counts equal to the 256-worker TLC run above |
| `AspenRaftCommitPreviousTerm.cfg` | | | `LeaderCompleteness`, 27-state trace |
| `AspenRaftVoteWithoutUpToDate.cfg` | | | `LeaderCompleteness`, 12-state trace |
| `AspenRaftAppendWithoutPrevMatch.cfg` | | | `LogMatching`, 16-state trace |
| `AspenRaftReadWithoutCurrentCommit.cfg` | | | `ReadIndexLinearizable`, 16-state trace |
| `AspenRaftMinorityQuorum.cfg` | | | `ElectionSafety`, 9-state trace |
| `AspenRaftFiveMinorityQuorum.cfg` | | | `ElectionSafety`, 9-state trace |
| `AspenRaftRejoinWithoutStickiness.cfg` | | | `RejoinKeepsTerm`, 5-state trace |
| `AspenRaftRejoinWithoutPreVote.cfg` | | | `RejoinKeepsTerm`, 2-state trace |

`AspenRaftPreVoteRejoinFiveFull.cfg` (five voters at the three-voter rejoin
bounds), which TLC did not finish in 25 minutes: warpspec on the CPU (8
threads, `--slots 2^29`) passes, 891,851,922 generated, 73,586,529 distinct,
depth 35, widest level 8,371,496, in 275 s of search after a 13-minute compile.
No term rises above the held leader's (`RejoinKeepsTerm`) and every safety
invariant holds at those bounds.

GPU mode works on the GB10 (the smoke run above), but compiling these models'
kernels to PTX is the bottleneck: cuda-oxide compiles the generated code twice
(the `expand` and `expand_inline` kernels) in one rustc process. The kernel
builds for `AspenRaftReordering.cfg` and `AspenRaftPreVoteRejoin.cfg` (5 MB)
had not finished after 2 h 15 min, nor the one for
`AspenRaftPreVoteRejoinFiveFull.cfg` (8.8 MB) after 2 h 52 min, and were
stopped on 2026-12-03. The results here are CPU results.

### The disk-loss model

`AspenRaftDiskLoss.tla` generates 4.6 to 5.2 MB of Rust for three voters and
10.3 MB for five; it runs as

```sh
warpspec check --cpu --json --threads 4 --slots 2^28 --no-trace AspenRaftDiskLoss.tla AspenRaftDiskLossFull.cfg
```

**Encoding equality.** Observed on 2026-12-03 on the Spark, TLC 2.19, the
model before the slot encoding (`AspenRaft.tla` and `AspenRaftDiskLoss.tla` of
`50ef82c6e`) against after it (before the fidelity changes), at the bounds then
committed (the baseline at log length 2, today's `AspenRaftDiskLossFull.cfg`
without the fidelity changes). Before and after agree exactly:

| Config | Workers | Generated | Distinct | Verdict |
| --- | --- | --- | --- | --- |
| `AspenRaftDiskLossFreshCohort.cfg` | 1 | 14,352 | 3,349 | `FreshCohortNeverElects`, depth 19, 19-state trace |
| `AspenRaftDiskLossNaiveRestart.cfg` | 1 | 30,244 | 5,438 | `ElectionSafety`, depth 10, 10-state trace |
| `AspenRaftDiskLossVoteBeforeCatchUp.cfg` | 1 | 9,544,497 | 1,408,718 | `LeaderCompleteness`, depth 21, 21-state trace |
| `AspenRaftDiskLossPreVoteFreshCohort.cfg` | 1 | 2,135 | 349 | `FreshCohortNeverElects`, depth 22, 22-state trace |
| `AspenRaftDiskLoss.cfg` (log length 2) | 8 | 345,395,233 | 43,435,073 | pass, empty queue (before 64 min, after 106 min on a loaded Spark) |

`AspenRaft.cfg` on the merged tree, one worker: 13,434,718 generated,
1,384,693 distinct, depth 39, pass, as before the encoding.

**Final model, TLC and warpspec.** With the round refs and snapshot-aware
reports, TLC (Spark) and warpspec CPU agree exactly:

| Config | TLC workers | Generated | Distinct | Verdict (TLC = warpspec) |
| --- | --- | --- | --- | --- |
| `AspenRaftDiskLoss.cfg` (campaign, log length 1) | 8 | 30,613,555 | 4,046,659 | pass, depth 74 (TLC 534 s on a loaded Spark; warpspec 112 s, 4 threads) |
| `AspenRaftDiskLossFreshCohort.cfg` | 1 | 17,103 | 4,022 | `FreshCohortNeverElects`, 19-state trace |
| `AspenRaftDiskLossSnapshotOnlyReport.cfg` | 1 | 15,275 | 4,597 | `SnapshotOnlyReportNeverCounted`, 13-state trace |
| `AspenRaftDiskLossNaiveRestart.cfg` | 1 | 30,244 | 5,438 | `ElectionSafety`, 10-state trace |
| `AspenRaftDiskLossVoteBeforeCatchUp.cfg` | 1 | 10,090,417 | 1,514,503 | `LeaderCompleteness`, depth 21, 21-state trace |
| `AspenRaftDiskLossPreVoteFreshCohort.cfg` | 1 | 2,615 | 429 | `FreshCohortNeverElects`, 22-state trace |

warpspec on `AspenRaftDiskLossFull.cfg` (three terms, log length 2): pass,
382,248,796 generated, 48,907,344 distinct, depth 92, in 169 s of search on 4
threads (43,435,073 distinct before the fidelity changes), run on the final
model before `ReceiveDL`'s tests were reordered (the same handler for every
message). The base configurations re-run on the final `AspenRaft.tla` match
the table above wherever they finished. TLC on `AspenRaftDiskLossPreVote.cfg`
(final model, 8 workers): pass, 76,142,755 generated, 8,254,665 distinct,
depth 85, 1,256 s (7,670,774 distinct before the fidelity changes); its
warpspec run had not finished.

**Still running on 2026-12-03 at this writing, not yet evidence:** TLC on
`AspenRaftDiskLossFiveMajorityFloor.cfg` (one worker; final model, and before
and after the encoding), the "after" equality run of
`AspenRaftDiskLossPreVote.cfg`; warpspec on `AspenRaftDiskLossFive.cfg`,
`AspenRaftDiskLossFourTerms.cfg`, `AspenRaftDiskLossFull.cfg` (final file),
`AspenRaftDiskLossPreVote.cfg`, `AspenRaftDiskLossFiveMajorityFloor.cfg`,
`AspenRaftPreVoteRejoinFiveFull.cfg` and the remaining five-voter base
configurations.

Non-claim: warpspec is a second, younger checker cross-validated on these
configurations by exact agreement with TLC; its passing result on
`AspenRaftPreVoteRejoinFiveFull.cfg` has no TLC counterpart within the
campaign's limit and is evidence only to that extent. TLC remains the
campaign's checker, and the bounded-model non-claims below apply to both.

## Non-claims

- **Not the Rust code.** The model is hand-written from the transition
  function; no refinement mapping or trace validation ties it to the
  implementation. Bugs in effect execution, durability ordering, the executor,
  Iroh transport, timers or the application are out of scope. The live-trace
  diagnostic is the separate route to implementation conformance.
- **Bounded.** Small terms, logs, reads and network capacity; symmetry over
  servers in the general configs. A larger instance can contain counterexamples
  these bounds miss.
- **Abstractions.** Entries are identified by term (commands, request refs and
  the duplicate window are not modeled); one pending read per leader; snapshots
  carry the compacted log prefix as a ghost; persistence is atomic and
  uncorrupted (no split durable writes or torn snapshots).
- **Not modeled.** Membership change, rejoin/recovery rounds and vote fencing
  (`ReplicaRejoin`), drain/stop lifecycle, lease and local-stale reads, fencing
  and config epochs, message batching beyond one entry, and liveness or timing.
- No release authority, production linearizability or fault-tolerance claim
  follows from a passing bounded check.
