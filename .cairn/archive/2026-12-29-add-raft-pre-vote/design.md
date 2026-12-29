## Context

- **Core:** `election::handle_timeout` raised the term, voted for itself, persisted both and sent `RequestVote` to every peer. `observe_higher_term` makes every recipient adopt a higher term before dispatch, so one member's timeout deposes a healthy leader. A follower re-arms its election timer on every current-term `AppendEntries`, `ReadProbe` and `InstallSnapshot` and records the sender as `leader_id`. The core has no clock: a leader counts its own heartbeats (`QuorumContact`, R6), a follower only knows that its timer has or has not fired.
- **Shell timers:** `TokioReplicaPort::election_delay_for` draws every election delay from `[election_min_ticks, election_max_ticks]` and keeps the draw while term and role are unchanged, so every armed election timer lasts at least the minimum election timeout.
- **Leader quorum contact (R6):** a leader cut off from a quorum keeps its role and term and refuses new linearizable reads; there is no CheckQuorum step-down, because the fast path needs every proposal appended at its position.
- **Wire:** every Raft message travels in `raft-message-envelope-v1` (canonical Preserves, BLAKE3 envelope ref), admitted by `validation::ingress` (binding, generation, membership, epochs, embedded sender) and bound to the Iroh-authenticated peer. An unknown message record fails `parse_replica_message` and the frame is rejected.
- **Fast-path simulation:** scripted and seeded schedules fire one replica's election timer as one input (`timeout:<node>`); other replicas' time does not pass. Several hazard scripts fire a follower's timer right after it heard a healthy leader to stage a leader change.

## Decisions

### Decision: A pre-candidate is a follower with a volatile round

**Choice:** no new `ReplicaRole`. `ReplicaState::pre_vote: Option<PreVoteRound { term, round_ref, grants }>` marks a pre-candidate; `election::poll::begin` makes the timed-out voter a follower with no leader, arms a fresh election timer and uses that timer's ref as the round ref. A quorum of grants calls `election::begin_campaign`, the old timeout body, from the message step, so the plan's hard-state write precedes the `RequestVote` sends and `finish_message` arms the timer for the new term.

**Rationale:** a new role would ripple through every role match in the shell, the evidence codecs and the fast-path codec for no behaviour a field does not give. Using the timer ref as the round identity needs no new identity port: it is already a canonical content ref unique per term and timer sequence, as the recovery rounds use it.

**Alternatives rejected:** identifying rounds by term alone (a grant from an earlier round of the same term would count, so a voter that granted, then heard a leader, then had its old grant delivered could still help depose that leader); a `PreCandidate` role.

### Decision: Stickiness is a follower's leader contact, ended by its own timer or an explicit lapse

**Choice:** `ReplicaState::is_leader_contact_fresh` is set by `poll::observe_leader_contact` wherever a current-term leader message re-arms the follower's timer (`replication::become_follower`, `read::handle_probe`, `snapshot::handle_install`) and cleared by the follower's election timeout, a term change, a granted vote, a stop, a restart and `ReplicaEvent::LeaderContactLapsed`. A follower refuses a pre-vote while the flag holds and its leader is not the pre-candidate. A leader refuses while it has quorum contact. A candidate never refuses for stickiness.

**Rationale:** the core has no follower clock. The election timer is one: it is re-armed by each leader message and lasts at least the minimum election timeout, so a follower whose timer has not fired heard from its leader less than one armed timeout ago, and a follower that grants has not heard from a current leader within the minimum election timeout, as the dissertation requires. It refuses a little longer than strictly needed (until its own randomized timeout, not the minimum), which only delays an election after a real failure by at most the timeout spread. `LeaderContactLapsed` states the exact rule for a shell that has the clock; the live shells do not need it, and the fast-path simulation uses it to model time passing at one replica. A pre-vote from the leader the follower is following proves that leader no longer leads (a leader's election timeouts are stale events), so it is not refused for its own sake.

**Alternatives rejected:** a second shell timer at the minimum election timeout (one more timer lifecycle in every live, process and simulation shell for a bound the election timer already gives); deriving stickiness from `leader_id` (the simulation and shells route by it, so a lapse would have to forget the leader).

### Decision: A cut-off leader judges a pre-vote on the log alone; its followers judge by their own contact

**Choice:** `holds_fresh_leader` is true for a leader exactly while `quorum::is_cut_off_leader` is false. A cut-off leader therefore grants an up-to-date pre-vote and keeps its role and term until the real election's `RequestVote` (a higher term) reaches it. Its followers keep refusing while they still receive its appends.

**Rationale:** a cut-off leader has not heard from a quorum for an election timeout; treating its own leadership as fresh would let a leader partitioned from the majority block the majority's election wherever its vote is needed. Followers cannot see the leader's contact, and making them ignore appends from a cut-off leader would need a wire field or the CheckQuorum step-down R6 rejected for the fast path. The residual case is a one-way partition in which the cut-off leader's appends reach a follower whose answers are lost: that follower keeps refusing, so if every quorum needs it, no election succeeds until the link changes or the leader regains contact. A symmetric partition, a stopped member and every R6 campaign fault (stop, kill, restart) leave the majority side free to elect, because a follower that does not hear the leader loses contact when its timer fires.

### Decision: Neither side adopts a pre-vote's term; a response echoes the round

**Choice:** `PreVote.term` is the term the pre-candidate asks about (its current term plus one); `PreVoteResponse` echoes it and the round ref. `handle_message` skips `observe_higher_term` for both (`Message::is_pre_vote`), and the leader-contact record ignores them. The grant decision is the dissertation's: vote eligibility (not recovering, past a vote fence), an up-to-date log, no fresh leader. The voter also refuses a term it could not vote in as `handle_request_vote` judges it, one below its current term or its current term after a vote for another candidate (`poll::is_vote_free_for`), so a grant never promises a vote the voter already gave away.

**Rationale:** adopting the asked-about term would be exactly the disruption pre-vote exists to remove, and a response that carried the voter's real term would be zero for a group that never elected, which the wire forbids. A pre-candidate with a stale term learns the current one from the real election's vote responses or the leader's next message, as before.

### Decision: The real `RequestVote` is unchanged

**Choice:** `handle_request_vote` keeps its rules; granting a vote now also ends leader contact and any open round.

**Rationale:** every `RequestVote` now follows a quorum of pre-votes, and the dissertation's stickiness rule for `RequestVote` would only matter for a member that skips pre-vote, which this protocol does not admit in a cohort that upgrades together.

### Decision: New wire records in the existing envelope; a mixed cohort fails closed

**Choice:** `pre-vote` (term, candidate, round ref, last log index and term, epochs) and `pre-vote-response` (term, voter, round ref, decision, epochs) in `parts/canonical/p003/body.rs`, inside `raft-message-envelope-v1`, with the embedded-sender, round-ref and epoch checks of every other message and the same Iroh authentication. The envelope schema keeps its version: every existing record encodes byte for byte as before, and no other record changes.

**Rationale:** the cohort upgrades all members together. A member built before pre-vote refuses both records (`unsupported canonical Raft message variant`) and its listener rejects the frame, so it never answers; a member built after never starts an election without a quorum of pre-votes. A mixed cohort therefore cannot run a pre-vote round across the version boundary, and newer members cannot elect until a quorum runs the new build: it fails closed rather than mixing the two election rules silently. Older members keep their old behaviour, so their timeouts still start elections at once until they are upgraded.

### Decision: The fast-path simulation gets an explicit lapse input; scripts change inputs only

**Choice (operator decision, 2026-12-02):** keep stickiness. `Action::LapseLeaderContact` (`lapse:<node>`) sends `LeaderContactLapsed` to one follower that holds contact, on a fault step whenever its timer could fire, spending no budget and firing no timer. Scripts insert lapses where their scenario intends the followers to have lost the leader (`choose("lapse:node-2")`, or `Directive::ChooseEvery("lapse:")` after a leader fails); every oracle and expected outcome is unchanged. `tests/schedules/stickiness.rs` keeps `view_straddle_three` without the lapse as the regression test: node-2 refuses, node-1 never leads, no term rises. The live fast-path process harness gets the same input as a `Lapse` script command. Explorer coverage moves (fewer elections, more fast commits, a new `lapse` verb); the numbers are in the verification notes. To keep view changes explored, `Action::Depose` (`depose:<node>`) models a leader's messages being delayed past one election timeout. It is eligible and spends budget exactly as `timeout:<node>`. In one step it ticks every leader's heartbeat timer until the leader is cut off, keeping what that leader sends in flight, lapses every follower's leader contact, fires the node's timer and delivers that pre-vote round's frames. `explore.rs` then requires every fault-profile summary to show `acknowledge-discarded-stale`, `persist-discarded-stale` and `install-ignored-stale` above zero and more than three `recovery-agreed` per two seeds.

**Rationale:** the simulation fires one replica's timer without time passing elsewhere, so any stickiness rule refuses those scripted leader changes; the lapse is the missing input, the window between the minimum election timeout and a follower's own randomized timeout.

### Decision: Model the round in `AspenRaft.tla`, and check stickiness in a rejoin scenario

**Choice:** with `PreVote = TRUE`, `Timeout` opens a round, `SendPreVote`, `HandlePreVote` (no state change; a leader outside the scenario may or may not be cut off, since the model has no clock), `HandlePreVoteResponse` (a quorum runs `BeginElection`), `LapseContact`, and contact set by current-term leader messages and cleared by timeouts, term changes, granted votes and restarts. The model counts grants by round term, a superset of the code's round-ref check. With `PreVote = FALSE`, `Timeout` is the earlier election start and the pre-vote state never moves (`PreVoteOffIsInert`). Operator decision (2026-12-02): every existing configuration runs with `PreVote = FALSE` at its existing bounds, so its state graph and counts are the earlier ones, and the pre-vote checks live in new configurations: `AspenRaftPreVote.cfg` (safety from the empty state with pre-vote on) and the rejoin scenario. A `Rejoiner` constant selects a scenario whose `Init` is a reachable state (a leader of term 1 committed its no-op everywhere and every follower hears it); quiet members never lapse, restart or time out while they hold contact, and the quiet leader keeps quorum contact. `RejoinKeepsTerm` (no term above 1) is checked with three and five voters; the mutant `pre-vote-without-stickiness` and the rejoin scenario with `PreVote = FALSE` must violate it.

**Rationale:** pre-vote and stickiness only restrict when a server may become a candidate, and their messages change no term, vote or log. Every `PreVote = TRUE` behaviour projects, by forgetting the pre-vote variables and messages, onto a `PreVote = FALSE` behaviour: pre-vote steps are stutters, a round opened by a candidate is `Restart`'s effect on it, and a quorum of grants is the earlier `Timeout`. The safety invariants read none of the pre-vote variables, so the existing configurations' results carry over; this was checked action by action, not mechanically, and `docs/raft-tla.md` records the argument and its one gap (no restarts in `AspenRaftFive.cfg`). The rejoin scenario states the availability property as an invariant, and the mutants show it is not vacuous.

## Risks / Trade-offs

- **Slower election after a real leader failure:** a follower grants only once its own timer fired, so an election takes up to one more election timeout spread than before (the same for the follower whose pre-vote failed).
- **One-way link with a cut-off leader:** described above; it needs asymmetric loss and does not occur in the cohort's fault campaigns.
- **Grants within a round:** a voter's grant counts for its round even if the voter hears a leader before the grant arrives; rounds close at the pre-candidate's next timeout.
- **Model bounds:** the general configurations keep their bounds by running with pre-vote off; the pre-vote-on configurations use smaller bounds (recorded in `docs/raft-tla.md`).
