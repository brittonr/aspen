## Phase 1: Kernel voter counts (P1)

- [x] [serial] Replace `STATIC_VOTER_COUNT` and `STATIC_QUORUM_COUNT` with `StaticVoterCount { Three, Five }` (`model/voters.rs`), and add `StaticMembership::quorum_count()`. Bind the count in `MembershipBinding` and `validate_profile`. Admit either count in state validation. Derive the quorum for elections, commit, reads and repair, and the rejoin round size, from the admitted voter set. r[molten.consensus.live_raft_static_voter_counts]
- [x] [parallel] Add the kernel tests below. r[molten.consensus.live_raft_static_voter_counts]
  - exhaustive tests over every peer subset of votes, append acknowledgements and read acknowledgements for three and five voters;
  - majority-intersection math;
  - Hegel properties for duplicated and reordered votes and acknowledgements;
  - the drawn-schedule leader and agreement property over five voters;
  - denial of four, six and mixed counts, and of an undersized effect bound;
  - a five-voter commit with two voters down, then snapshot catch-up of both.

## Phase 2: Registry and shell (P2)

- [x] [serial] Add `live-raft-static-5-v1` with `live_raft_five_voter_engine_descriptor()` (`roster/engine/production/quintet.rs`), policy-gated and outside the default registry, with tests that it is denied and never admitted by the three-voter policy or approval. r[molten.consensus.live_raft_static_voter_counts]
- [x] [serial] Map implementation profiles to voter counts (`src/fabric_consistency/raft/kernel/voters.rs`). Admit the group's count at start, and carry each count's own production decision in start and recovery plans and in `is_plan_production_denial`. Accept either count in quorum evidence. Add shell tests for five-voter plans, four, six, mixed and unknown profiles, and cross-profile messages. r[molten.consensus.live_raft_static_voter_counts]
- [x] [serial] Add the five-process loopback harness (`live_process/quintet/`). It covers election, commit with every voter, commit with two of five down, no commit with three of five down, and restart from durable state with re-election and a new commit on every voter. r[molten.consensus.live_raft_static_voter_counts]
- [x] [parallel] Lower three- or five-member cohorts and recipes onto the matching profile, and admit three or five reliability-host peers, with positive and negative tests. r[molten.consensus.live_raft_static_voter_counts]

## Phase 3: Model, docs and validation (P3)

- [x] [parallel] Add the five-server TLC baseline and the two-vote-quorum mutant to the production Raft campaign. r[molten.consensus.live_raft_static_voter_counts]
- [x] [parallel] Document the five-voter profile in `docs/distributed-system-fabric.md` and `docs/distributed-testing.md`. r[molten.consensus.live_raft_static_voter_counts]
- [x] [serial] Validate the change. r[molten.consensus.live_raft_static_voter_counts]
  - focused kernel, registry, shell, recipe and loopback tests, with the three-voter loopback suites unchanged;
  - Clippy with `-D warnings`, both with and without `--all-targets`;
  - Octet clean across every workspace member;
  - the no-std plan check;
  - the inherited Tracey debt guard;
  - strict Cairn validation.

## Verification (2026-11-29, RaftFiveVoters)

All runs were on leviathan via `aremote`/`anix`.

- `cargo test -p molten-raft-core`: 75 passed. This includes exhaustive subset tests for three and five voters, the Hegel duplicate and reorder properties, the five-voter schedule property, the 4/6/mixed denials, and five-voter snapshot catch-up.
- `cargo test -p molten-coordination-core`: 51 passed, including `roster::tests::quintet::*`.
- `cargo test -p molten --lib -- live_process fabric_consistency::raft::tests service::recipe service::tests`: 47 passed. Both `three_elects_commits_reads_and_catches_up` (unchanged) and `quintet::five_elect_commit_survive_two_crashes_stop_at_three_and_restart` are among them.
- The broader filter, with `fabric_consistency::raft` and `capability_qualification::products::control_plane` added: 158 passed, 1 ignored (pre-existing).
- Stress: the five-process test passed 4 times sequentially and 4 times concurrently.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo clippy --workspace -- -D warnings`: clean. `cargo clippy -p molten --lib --tests --features chaoscontrol-conformance -- -D warnings`: clean.
- `cargo octet check --artifact-dir target/octet` (default scope, every member): 0 findings.
- `anix build .#checks.x86_64-linux.{inherited-tracey-debt,molten-raft-core-no-std,molten-coordination-core-no-std}`: all three passed (Tracey `verdict=pass`).
- TLC 2.19 (nixpkgs `tlaplus` 1.7.4), run directly rather than through `checks.production-raft-model`:
  - `AspenRaftFive.cfg`: no error, 6,174,615 distinct states, 0 left on queue, 582 s with 8 workers;
  - `AspenRaftFiveMinorityQuorum.cfg`: `ElectionSafety` violated with a 9-state trace.
- `cairn gate proposal|design|tasks`: PASS. `cairn validate --strict`: valid.

## Verification (2026-12-02, parent, before archive)

Every task was done on 2026-11-29, but the change was never synced. Recheck on `molten` `d8c4b40f1` (Aspen R6 and the archives since):

- `aremote 'cargo test -p molten-raft-core'`: 83 passed.
- `aremote 'cargo test -p molten --lib -- live_process fabric_consistency::raft::tests service::recipe service::tests'`: 70 passed.
- On `5e99a6778`, which has the same code: `aremote 'cargo nextest run --profile ci'` 2979 passed, 43 skipped; Clippy clean; Octet `Status: clean`, 0 findings. On `249e20feb` (R6): all 138 `checks.x86_64-linux.*` built, including `production-raft-model`.
