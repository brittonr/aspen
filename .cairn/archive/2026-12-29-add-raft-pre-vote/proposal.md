## Why

Before the operator admits Aspen's live Raft coordination service (`raft` / `live-raft-static-v1`) to production for `onix-home-lan-3vm-v1`, the R7 review's risk 4 is fixed in code: Raft has no pre-vote. A voter whose election timer fires starts an election in the next term at once (`election::handle_timeout`), and every voter that hears the higher term adopts it, so the leader steps down even when it still holds a quorum. On the R6 cohort the term rose from 4 to 6 during the leader-survivor majority stop, most likely because a returning member's timer fired before it heard the surviving leader, and once from 4 to 5 on an idle cohort. Safety held each time; availability did not: every such election costs a leader change, a no-op commit and the fast path's view change.

## What Changes

- **Raft core (`crates/molten-raft-core`):** pre-vote with leader stickiness (Raft dissertation §9.6), in the new module `transition/election/poll.rs`.
  - An election timeout opens a volatile pre-vote round (`ReplicaState::pre_vote`) for the next term and sends `Message::PreVote`; term and vote are unchanged and nothing is persisted.
  - A voter grants only if it could vote in that term, the pre-candidate's log is at least as up to date as its own, and it holds no fresh leader: a follower that heard a current-term leader since its election timer last fired (`ReplicaState::is_leader_contact_fresh`), or a leader with quorum contact. Answering changes no state.
  - Only a quorum of grants of the open round, self included, starts the real election (`election::begin_campaign`). Responses name their round (`round_ref`), so a response to an earlier or closed round is ignored.
  - `ReplicaEvent::LeaderContactLapsed` lets a shell end a follower's leader contact before its own timer fires. The live shells do not send it: the election timer, armed for at least the minimum election timeout, ends contact there. The fast-path simulation sends it.
  - A leader cut off from a quorum (`is_cut_off_leader`) judges a pre-vote on the log alone; its followers judge by their own contact.
- **Shell and transport:** the canonical codec gains the `pre-vote` and `pre-vote-response` records inside the existing `raft-message-envelope-v1`, with the same sender check, admission and Iroh peer authentication; wire validation checks their round ref. The shell's quarantine and recovery resets and the fast-path simulation's restart clear the new volatile state.
- **Fast-path simulation:** a new input `lapse:<node>` lapses one follower's leader contact without firing its timer, in the explorers' alphabet and in scripts through `Directive::ChooseEvery`. Scripts that need another replica to win an election first lapse the followers whose grants they need; no oracle or expected outcome changes. A scripted twin of `view_straddle_three` without the lapse is the stickiness regression test.
- **TLA+:** `AspenRaft.tla` models the round (`Timeout` opens it, `SendPreVote`, `HandlePreVote`, `HandlePreVoteResponse`, `BeginElection`, `LapseContact`) and keeps every safety invariant; a rejoin scenario with three and five voters checks `RejoinKeepsTerm`, with two seeded mutants that break it.
- **Tests:** core unit tests in three- and five-voter groups, a bounded Hegel property, a multi-process reliability harness scenario, and the fast-path stickiness twin.
- **Docs:** `docs/raft-tla.md` and `docs/distributed-system-fabric.md`.

## Impact

- **Files**:
  - `crates/molten-raft-core/src/{admission.rs,model/input.rs,model/status.rs,transition.rs}`, `transition/{client,election,message,rejoin,wire}.rs`, `transition/election/poll.rs` (new), `transition/message/{read,replication,snapshot}.rs`, `transition/validation.rs`, `transition/validation/ingress.rs`, with tests in `tests/steps/canvass.rs`, `tests/steps/canvass/rounds.rs` and `tests/support/elections.rs` (new) and updated election helpers in `tests/{support.rs,properties.rs,liveness.rs,rejoin.rs,steps.rs,barrier/*,steps/*}`;
  - `src/fabric_consistency/raft/{canonical/mod.rs,parts/canonical/p000/body.rs,parts/canonical/p003/body.rs (new),executor/effects.rs,parts/recovery/p000/body.rs}`;
  - `src/fabric_simulation/fastpath/{model/{membership,wire}.rs,scheduler/{actions,choices,driver}.rs,tests/{mod,schedules}.rs,tests/schedules/{client,stickiness}.rs}`;
  - `src/reliability/service/harness/{mod.rs,scenarios/rejoin/scenario.rs}`, `src/reliability/service/recipe/{node.rs,network.rs,snapshot/install.rs}` and `harness/support/cohort.rs` (a test-only `retick` that scales a node's transport timeout with its tick);
  - the shell test migrations to a real pre-vote round: `src/fabric_consistency/raft/{canonical/tests.rs,canonical/observation.rs,executor/loss.rs,executor/tests/campaign.rs,durability/compaction.rs,live_cluster/{workflow,regressions}.rs,live_cluster/trace/capture.rs,live_process/fastpath/{act,turn}.rs,live_process/fastpath/codec/{script,decode}.rs,live_process/fastpath/scenarios/steps.rs}`, and a timeout override for one slow recipe test in `.config/nextest.toml`;
  - `verification/tla/AspenRaft.tla` (pre-vote behind a `PreVote` constant, the rejoin scenario), every `AspenRaft*.cfg` (`PreVote = FALSE`), five new configs, `raft-campaign.mjs` and its test;
  - `docs/raft-tla.md`, `docs/distributed-system-fabric.md`.
- **Testing**: `cargo test -p molten-raft-core`; the nextest filter `fabric_consistency::raft|fabric_simulation|live_reliability|collaborationscope`; Clippy, Octet, `cargo fmt`; the flake checks `production-raft-model`, `consensus-fastpath-model-parity` and `inherited-tracey-debt`; strict Cairn validation and the three gates.
- **Behaviour**:
  - A member whose timer fires while a quorum, the leader included, keeps hearing a leader with quorum contact no longer raises the term; it keeps opening refused rounds until the leader's next message reaches it.
  - After a leader fails, its followers grant pre-votes once their own election timers fire, so an election can take up to one more randomized election timeout than before.
  - A real `RequestVote` is handled as before; it is only sent after a quorum of pre-votes.
- **Rollout**: a protocol change. The cohort upgrades all members together. A member built before pre-vote refuses the new records as an unsupported variant, and its timeouts still start elections at once; a member built after never starts an election without a quorum of pre-votes. A mixed cohort therefore fails closed: no pre-vote round can succeed across the version boundary, so the newer members cannot elect until enough of the cohort runs the new build, and the older members keep their pre-change behaviour.
- **Non-claims**:
  - No CheckQuorum step-down; a cut-off leader keeps its role and term (R6). A follower that still receives a cut-off leader's appends keeps refusing, so a one-way link that delivers the leader's appends but loses the follower's answers can keep a group from electing until the link changes.
  - A grant given in a round counts for the whole round, even if its voter hears a leader before the grant arrives; a round lives at most one election timeout.
  - No production campaign evidence; the cohort rerun is the parent's.
