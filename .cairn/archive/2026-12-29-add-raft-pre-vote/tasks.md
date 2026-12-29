## Phase 1: Raft core

- [x] [serial] Pre-vote round and leader stickiness in `transition/election/poll.rs` (`begin`, `handle_request`, `handle_response`, `observe_leader_contact`, `handle_lapse`, `validate`), `election::begin_campaign`, `Message::{PreVote,PreVoteResponse}`, `ReplicaEvent::LeaderContactLapsed`, `ReplicaState::{is_leader_contact_fresh,pre_vote}`; no term observation for pre-vote messages. r[molten.consensus.raft_pre_vote] r[molten.consensus.raft_leader_stickiness]
- [x] [parallel] Core tests `tests/steps/canvass.rs` and `tests/steps/canvass/rounds.rs` (three and five voters: refused while the leader is fresh and granted after the timeout or a lapse, a cut-off leader judges on the log alone, log check, recovering refuses, a failed round persists nothing, a quorum starts the real election, stale responses ignored) and the Hegel property `hegel_a_pre_vote_never_changes_persistent_state`; election helpers in `tests/support/elections.rs`. r[molten.consensus.raft_pre_vote] r[molten.consensus.raft_leader_stickiness]
- [x] [serial] Review fix: `poll::handle_request` refuses a pre-vote for a term below the voter's current term, or for its current term after a vote for another candidate (`poll::is_vote_free_for`, the `RequestVote` vote check); core tests in `tests/steps/canvass/terms.rs` (three and five voters); `HandlePreVote` in `AspenRaft.tla` gains the same guard. r[molten.consensus.raft_pre_vote]

## Phase 2: Shell, transport and simulation

- [x] [serial] Canonical `pre-vote`/`pre-vote-response` records (`parts/canonical/p003/body.rs`) in the existing envelope; restart and quarantine resets; fast-path descriptors. r[molten.consensus.raft_pre_vote]
- [x] [serial] Shell tests that elected with one `ElectionTimeout` now drive a real pre-vote round (`campaign` helper, `executor/tests/campaign.rs::run_to_election`, live-cluster `elect_node_a`, fast-path process `Lapse` command); assertions kept and moved to the step that starts the election, plus assertions on the timeout step. r[molten.consensus.raft_pre_vote]
- [x] [serial] Review fix: `fabric_consistency::tests::live_service::scoped_executes_startup_and_current_timer_through_separate_ports` drives node B's pre-vote grant through `ScopedLiveReplica::handle_event` before asserting candidacy; its port-count and stale-timer assertions are kept (the timeout step, then the election step). r[molten.consensus.raft_pre_vote]
- [x] [parallel] Fast-path simulation lapse input (`Action::LapseLeaderContact`, `Directive::ChooseEvery`), script lapses (inputs only, oracles unchanged) and the stickiness twin `tests/schedules/stickiness.rs`. r[molten.consensus.raft_leader_stickiness]
- [x] [serial] Explorer view-change coverage (operator decision, 2026-12-02): `Action::Depose` (`depose:<node>`) models a leader's messages delayed past one election timeout. It is eligible and spends budget exactly as `timeout:<node>`, and keeps the leader's frames in flight. `explore.rs` floors: in each fault-profile summary, `acknowledge-discarded-stale`, `persist-discarded-stale` and `install-ignored-stale` > 0 and `recovery-agreed` > runs × 3 / 2. r[molten.consensus.raft_leader_stickiness]
- [x] [parallel] Reliability harness scenario `harness/scenarios/rejoin/scenario.rs` (`a_follower_restarting_while_the_leader_keeps_its_quorum_raises_no_term`), with a test-only `retick` so the fast rejoiner's transport timeout follows the recipe's rule. r[molten.consensus.raft_leader_stickiness]

## Phase 3: Model and docs

- [x] [serial] `AspenRaft.tla`: pre-vote behind `PreVote`, `PreVoteOffIsInert`, rejoin scenario and `RejoinKeepsTerm`; existing configs at `PreVote = FALSE` and unchanged bounds; `AspenRaftPreVote.cfg`, the 3- and 5-voter rejoin configs and two mutants wired into `raft-campaign.mjs`. r[molten.consensus.raft_leader_stickiness]
- [x] [parallel] `docs/raft-tla.md` (actions, projection argument, configs, results) and `docs/distributed-system-fabric.md` (pre-vote and stickiness). r[molten.consensus.raft_pre_vote]

## Phase 4: Validation

- [x] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.consensus.raft_pre_vote] r[molten.consensus.raft_leader_stickiness]

## Verification (2026-12-02, add-raft-pre-vote)

- Fails before fix, with scratch edits since reverted:

  | Scratch edit | `cargo test -p molten-raft-core pre_vote` | stickiness twin | rejoin scenario |
  | --- | --- | --- | --- |
  | `holds_fresh_leader` → `false` | 5 passed, 3 failed: the fresh-leader refusal, the cut-off leader and the failed-round tests | fails at the node-2 refusal | fails: node-a leaves term 1 after node C joins |
  | `handle_timeout` back on the old election path | 0 passed, 8 failed, Hegel property included | fails | fails |
  | restored | 8 passed | passes | passes |

  The model shows the same: `AspenRaftRejoinWithoutPreVote.cfg` and `AspenRaftRejoinWithoutStickiness.cfg` both violate `RejoinKeepsTerm`.
- `aremote 'cargo test -p molten-raft-core'`: 91 passed.
- `aremote "cargo nextest run -p molten --no-fail-fast -E 'test(/fabric_consistency::raft|fabric_simulation|live_reliability|collaborationscope/)'"`: 438 passed of 438.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean.
- `anix build -L .#checks.x86_64-linux.production-raft-model`: built, all 17 runs as expected.
  - Earlier configs run with `PreVote = FALSE` and reach the same distinct-state counts as the 2026-11-26 table.
  - Pre-vote baseline: 1,243,778 distinct. 3-voter rejoin: 144,672. 5-voter rejoin: 1,376.
  - Both rejoin mutants violate `RejoinKeepsTerm`.
  - Counts are in `docs/raft-tla.md`.
- `consensus-fastpath-model-parity`: pass 6.
- `inherited-tracey-debt`: `verdict=pass` (3273 requirements, 805 covered, 0 dangling).
- Fast-path explorers (`local://prevote-explorer-coverage.md`, old tree `0f6b4a8fa` against new): 13/13 explore tests and the whole fastpath module pass in both trees, and `explore.rs` is unchanged.
  - `timeout` 1695 → 1479; fast commits 116 → 138; fast seeds 61 → 69; `lapse` 0 → 590.
  - `acknowledge-discarded-stale` 125 → 0. Resume-before-marker caught on 31/32 seeds (was 31/32, one seed moved).
- `cairn validate --strict` and `cairn gate proposal|design|tasks add-raft-pre-vote`: pass.

## Verification (2026-12-02, explorer view-change coverage)

- `depose:<node>` models a leader's messages being delayed past one election timeout. In one step:
  - every active leader's heartbeat timer fires through the kernel until `is_cut_off_leader` holds. What it sends stays in flight for the scheduler to deliver, drop or duplicate later;
  - every follower holding leader contact lapses;
  - `node`'s election timer fires, and its pre-vote round's frames are delivered.
  - Eligibility and budget equal `timeout:<node>`'s. The plain `timeout` verb is unchanged, and no oracle, budget or scripted schedule changed.
- **Floors fail before the fix.** Run: a worktree copy with the `depose` option forced ineligible, which gives the pre-depose candidate lists and counters; `aremote 'cargo test -p molten --lib fabric_simulation::fastpath::tests::explore::seeded_ -- --nocapture --test-threads 4'`.
  - Result: 6 passed, 3 failed. The three fault-profile tests panic with `no acknowledge-discarded-stale`.
  - `recovery-agreed` is 72, 30 and 28, against floors of 72, 36 and 36.
- **Floors pass after the fix.** `aremote 'cargo test -p molten --lib fabric_simulation::fastpath::tests::explore -- --nocapture --test-threads 4'`: 13 passed.
- Fault-profile summaries, three voters 0..48 / five voters 0..24 / five voters 24..48 (old `0f6b4a8fa` → before fix → new):
  - `recovery-agreed` 156/53/58 → 72/30/28 → 105/42/42.
  - `acknowledge-discarded-stale` 13/9/10 → 0/0/0 → 7/9/6.
  - `persist-discarded-stale` 10/13/16 → 0/0/1 → 4/5/12.
  - `install-ignored-stale` 10/22/15 → 2/0/1 → 2/6/1.
- Totals over all 20 explorer summaries (old → before fix → new):
  - `recovery-agreed` 850 → 411 → 597;
  - `recovery-marker-committed` 648 → 349 → 503;
  - `acknowledge-discarded-stale` 125 → 0 → 55;
  - `persist-discarded-stale` 144 → 2 → 62;
  - `install-ignored-stale` 118 → 17 → 60.
- The old totals are not reached. Recoveries track the highest term reached, and before pre-vote every failed candidacy also raised the term and forced a re-election. Pre-vote removes those by design.
- Weighting `depose` 4:1 in seeded selection was measured and rejected: 603 recoveries, with two livelocked seeds. Every counter and verb is in `local://prevote-explorer-coverage.md`.
- `aremote 'cargo test -p molten --lib fabric_simulation::fastpath'`: 36 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: not clean. The two findings are in `src/fabric_consistency/tests/parts/live_service/p001/body.rs`, outside this scope:
  - `function_length` at line 140;
  - `catch_all_on_enum` at line 243.
  - The fast-path files changed here (`scheduler/{actions,choices}.rs`, `tests/explore.rs`) have none.
- `cargo fmt --all --check`: clean.
- `anix build -L .#checks.x86_64-linux.consensus-fastpath-model-parity`: built, pass 6 of 6.

## Verification (2026-12-02, review fixes)

- **Fails before fix.** With the `is_vote_free_for` conjunct removed from `poll::handle_request` (scratch edit, since restored), `aremote 'cargo test -p molten-raft-core --lib canvass::terms'`: 2 passed, 3 failed. The failures are `a_pre_vote_for_a_term_below_the_voters_own_is_refused`, `a_pre_vote_in_the_voters_term_is_refused_after_a_vote_for_another_candidate` and `a_real_vote_for_another_candidate_binds_the_voters_pre_vote_in_that_term`. The two grant tests pass either way, as positive controls.
- `aremote 'cargo test -p molten-raft-core'`: 96 passed, including the 5 new `canvass::terms` tests.
- `aremote "cargo nextest run --profile ci --workspace --no-fail-fast"`: 5056 passed, 43 skipped.
  - Two earlier runs failed only with nextest `double-spawn ... failed to exec`. A concurrent build in the shared per-worktree target dir replaced the test binary mid-run.
  - The passing run therefore ran from an isolated archive (`cargo nextest archive --workspace`, then `cargo nextest run --profile ci --archive-file … --workspace-remap . --extract-to …`).
  - The non-spawn failures from the first run all passed in a filtered rerun that also included the live_service test (24 of 24). They are `bounded_client::tests` ×3, `iroh_tests::idle_ingress_keeps_its_delivery_budget_and_accepts_a_later_frame`, `fastpath::bench::run::loopback_benchmark_smoke…` and `custody … remote_clearance_live_multihost…`.
  - The seeded five-replica explorer failures from that run were in the sibling explorer scope and pass in the archive run.
  - No test other than `live_service::scoped_executes_startup_and_current_timer_through_separate_ports` needed migrating. That includes `capability_qualification` and `collaborationscope`, whose peers answer the pre-vote over the network.
- After the Octet refactor of that test (stale-timer helper, `let`-`else` instead of a catch-all), `aremote "cargo nextest run --profile ci -p molten -E 'test(/live_service::/)'"`: 4 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`. The two `live_service/p001/body.rs` findings listed in the previous section are fixed.
- `cargo fmt --all --check`: clean.
- `anix build -L .#checks.x86_64-linux.production-raft-model`: built, all 17 runs as expected.
  - `HandlePreVote` now has the vote-eligibility guard. Only `AspenRaftPreVote.cfg` changes: 13,346,744 → 12,776,876 generated, 1,243,778 → 1,188,555 distinct, depth 52 → 55.
  - Every other run reaches its earlier counts. `docs/raft-tla.md` has the updated results and action table, and separates the general configs from the rejoin configs.
- `cairn validate --strict` and `cairn gate proposal|design|tasks add-raft-pre-vote`: pass.

## Verification (2026-12-29, fresh-HEAD closeout @ c2c5de30c)

- `cargo fmt --all --check`: clean.
- `cargo test --locked -p molten-raft-core -p molten-raft-runtime`: `molten-raft-core` 139 passed / 0 failed; `molten-raft-runtime` 28 unit + 5 `c3_live_raft_and_coordination` passed / 0 failed.
- `cargo clippy --locked -p molten-raft-core -p molten-raft-runtime --all-targets -- -D warnings` and `cargo clippy --locked -p molten --lib --tests -- -D warnings`: clean.
- `cargo nextest run --profile ci --locked -p molten --lib -E 'test(/fabric_consistency::raft|fabric_simulation::fastpath|live_service::|harness::scenarios::rejoin/)'`: 209 tests matched, exit 0 (0 failures; includes `rejoin::a_follower_restarting_while_the_leader_keeps_its_quorum_raises_no_term` and `fencing::three_processes_fence_stale_term_stale_epoch_foreign_and_non_leader_fast_frames`).
- `nix build --option builders '' --no-link .#checks.x86_64-linux.consensus-fastpath-model-parity`: built, 6/6 pass.
- Fresh-HEAD TLC runs on `verification/tla/AspenRaft.tla` (`tlaplus 1.7.4`):
  - `AspenRaftPreVoteRejoin.cfg`: 0 errors (`1,545,869` states generated, `144,672` distinct, 0 queued).
  - `AspenRaftPreVoteRejoinFive.cfg`: 0 errors (`10,641` states generated, `1,376` distinct, 0 queued).
  - `AspenRaftRejoinWithoutStickiness.cfg`: `Error: Invariant RejoinKeepsTerm is violated` (mutant killed as expected).
  - `AspenRaftRejoinWithoutPreVote.cfg`: `Error: Invariant RejoinKeepsTerm is violated` (mutant killed as expected).
  - Non-claim: the full 24-config `production-raft-model` derivation (which also runs long unrelated replication and disk-loss configs) was not re-run to completion on `c2c5de30c`; pre-vote baseline counts remain backed by the 2026-12-02 17-run build plus the 4 fresh-HEAD pre-vote rejoin/mutant TLC runs above.
- `cairn validate --strict`, `.#checks.x86_64-linux.cairn-validate-strict`, and `.#checks.x86_64-linux.doc-links`: pass.
