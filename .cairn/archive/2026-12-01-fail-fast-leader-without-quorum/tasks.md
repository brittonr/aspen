## Phase 1: Raft core

- [x] [serial] Track a leader's quorum contact in its heartbeats (`ReplicaState::quorum_contact`, `transition/election/quorum.rs`: `begin` in `become_leader`, `tick` in `handle_heartbeat_timeout`, `record` before message dispatch, cleared wherever leadership ends, validated with the state) and refuse linearizable reads as retryable while `is_cut_off_leader` holds (`transition/client.rs`). `client::handle_proposal` is unchanged: a cut-off leader appends every proposal at its next index, because the consensus fast path assigns a command its position before proposing it. The window `acknowledgement_window` is the minimum election timeout rounded up to whole heartbeats. r[molten.consensus.raft_leader_quorum_contact]
- [x] [parallel] Core tests in `tests/steps/outage.rs`: `a_leader_no_quorum_acknowledged_for_an_election_timeout_refuses_reads` (no-op committed before the leader goes silent), `a_cut_off_leader_still_appends_a_proposal_at_its_next_index`, `a_leader_a_quorum_keeps_acknowledging_serves_through_many_election_timeouts`, `once_the_followers_return_a_read_completes_within_one_heartbeat_round_after_many_refused_reads`, `hegel_a_leader_is_cut_off_exactly_when_no_quorum_answered_within_the_window` (reads refused exactly when cut off, proposals always appended). The write half of fail-fast is the host's (Phase 2). r[molten.consensus.raft_leader_quorum_contact]

## Phase 2: Reliability host

- [x] [serial] `runtime/operation.rs`: `perform` refuses at a cut-off leader with `protocol::LEADER_WITHOUT_QUORUM` (`leader-without-quorum-contact`, now a `pub const` in `public/protocol.rs`) after `require_write_fence` and just before `handle_event`, so a stale-term replay is still judged by the fence and a refused write is never proposed; `wait` answers a write uncertain and a read failed as soon as contact ends. Re-export `is_cut_off_leader` from `fabric_consistency::raft` and clear the record in the shell's quarantine and recovery resets and in the fast-path simulation's `membership::restarted`. r[molten.consensus.reliability_leader_quorum_fail_fast]
- [x] [parallel] Harness scenario `scenarios/survivor.rs`: `a_leader_left_without_a_quorum_refuses_work_at_once_and_recovers_when_its_followers_return` (detection within 6 s from node A's first refusal, then no operation waits more than 5 s, half its deadline). r[molten.consensus.reliability_leader_quorum_fail_fast] r[molten.consensus.raft_leader_quorum_contact]
- [x] [parallel] Fast-path order contract: `src/fabric_simulation/fastpath/tests/explore.rs` is unchanged from the base tree (`AcknowledgeBeforePersist` expects `[Recoverability]`). The first version refused proposals in the core and widened that expectation after five-voter seed 12 fired `CommittedOrderAgreement`; review showed a real violation (a refused, already fast-committed op-2 lost position 2 to op-3) and a no-defect sweep over seeds 48..1048 found 44 unsafe runs with the core refusal and 0 without. Both the widening and the core proposal refusal are removed; review finding 2 (refused markers and recovered commands never re-proposed) cannot occur because no proposal is refused. r[molten.consensus.raft_leader_quorum_contact]

## Phase 3: Docs

- [x] [parallel] `docs/distributed-system-fabric.md` (leader quorum contact; proposals still appended) and `docs/raft-tla.md` (the read guard only removes behaviours; no proposal is refused, so the argument holds for `AspenRaft.tla` and the fast-path model). r[molten.consensus.raft_leader_quorum_contact] r[molten.consensus.reliability_leader_quorum_fail_fast]

## Phase 4: Validation

- [x] [serial] Repository-wide validation: the full `nextest` CI profile, Clippy, Octet, the Tracey check, the flake checks, the cohort majority-stop campaign rerun with the leader as survivor, strict Cairn validation; then review, sync and archive (parent). r[molten.consensus.raft_leader_quorum_contact] r[molten.consensus.reliability_leader_quorum_fail_fast]

## Verification (2026-12-01, fail-fast-leader-without-quorum, after review)

- Fix disabled (`is_cut_off_leader` returning false): `aremote 'cargo test -p molten-raft-core outage'` 1 passed, 4 failed (the read refusal, the next-index append test at its cut-off precondition, the return-after-outage test, the Hegel property; the quorum-kept test passes as it should); `aremote 'cargo test -p molten --lib -- harness::survivor'` failed: "node A refuses work once no quorum answers it".
- `aremote 'cargo test -p molten-raft-core'`: 83 passed.
- Scratch `scratch_review_wide_sweep` (no planted defect, seeds 48..1048) on the final code: unsafe runs Three steady 0, Three fault 0, Five steady 0, Five fault 0; the scratch test was then deleted and `explore.rs` is identical to the base tree.
- `aremote 'cargo nextest run --profile ci -p molten -E "test(/fabric_consistency::raft|fabric_simulation|live_reliability|collaborationscope|replaycheck/)"'`: 427 passed, including the exploration tests with their planted-defect seeds (expectations unchanged) and `harness::survivor`.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir target/octet'`: 0 findings. `cargo fmt --all --check`: clean.
- `cairn validate --strict` and `cairn gate proposal|design|tasks fail-fast-leader-without-quorum`: pass.
- `anix build -L --keep-going .#checks.x86_64-linux.{production-raft-model,consensus-fastpath-model-parity,inherited-tracey-debt,nixos-vm-molten-coordination}`: all built (exit 0); fast-path parity 6 pass 0 fail, Tracey `verdict=pass` (baseline unchanged), VM script finished in 134.4 s.

## Verification (2026-12-01, re-review nits on `91741dee4`)

- Recovery wording corrected in the delta spec, proposal, design and `docs/distributed-system-fabric.md`: writes, reads and setup get the definite `fail`; a recovery's sample is refused the same way, so recovery answers uncertain (`recovery-quorum-currentness-unavailable`) at once. `protocol::LEADER_WITHOUT_QUORUM` documents the waiting case (proposed write uncertain, started read failed).
- `harness::survivor` sends a write fenced to `first.term + 1` after detection and asserts it is denied by "fenced to Raft term", not `leader-without-quorum-contact`. With the cut-off check moved back before `require_write_fence` it failed ("the fence judges a stale write", diagnostic `leader-without-quorum-contact`); restored, it passes.
- `aremote 'cargo test -p molten-raft-core outage'`: 5 passed. `aremote 'cargo test -p molten --lib -- harness::survivor'`: 1 passed. Clippy `-D warnings` clean, Octet 0 findings, `cargo fmt --all --check` clean, strict `cairn validate` and the three gates pass.

## Verification (2026-12-01, R6 integration `249e20feb`)

R6 is this change and `admit-snapshot-catch-up-heal-deadline` on R5, with the archives of `bound-stopped-peer-send-rounds` and `publish-node-state-records-durably`.

- `aremote 'cargo nextest run --profile ci'`: 2979 passed, 43 skipped.
- `aremote 'cargo octet check --artifact-dir target/octet'` and `aremote 'cargo octet check -p molten --artifact-dir target/octet-lib -- --lib'`: `Status: clean`, 0 findings each.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`, including `clippy` and `inherited-tracey-debt`: all built. `anix run .#nixos-vm-molten-module` and `anix run .#nixos-vm-multinode-signed`: exit 0.
- `cargo fmt --all --check` and strict `cairn validate`: pass.
- The startup source binding `molten-node-source-binding-v2` (`binding.json` `blake3:21de9e4b…09`, executable `blake3:3a2e1840…79`) and its attestation were built on leviathan and signed with `molten-source-signer-1`.
- The review fixes (`fb31c0f4a`) change only docs, a doc comment and the survivor scenario, so the cohort runs `249e20feb`.

## Verification (2026-12-01, production cohort `onix-home-lan-3vm-v1` at R6)

R6 (`249e20feb`) ran every register campaign on the cohort (onix-core `3eac9215`), all `bounded-live-valid`.

- `r6-20261201-majority-stop` (bd1 and a1-1 stopped, a3-1 survived): bounded-live-valid, checker valid. Every operation in the fault phase was answered within 270 ms, and all members were ready 12 s after the heal. The campaign record does not show which member led.
- `r6-20261201-majority-stop-leader-survivor` (onix-core `d246d951`: the same campaign from a reset that starts molten-vm-a3-1 first): bounded-live-valid, checker valid. An unchallenged probe of every member just before the run reported term 4 with a3-1 leading, so the survivor led when the majority stopped.
  - The fault phase took 10 s for a 5 s hold, and its 51 operations were all answered within 1.9 s (p50 10 ms). The two slowest were reads already waiting at a3-1 when it lost contact, answered `fail` when its acknowledgement window ran out.
  - No write waited out the 10 s request deadline, and all members were ready 11 s after the heal. At R5 (`r5-20261201-majority-stop`) the same survivor-leader case had a 100 s fault phase and 25 uncertain outcomes, and no member was ready within 30 s.
  - After the run every member reported term 6 with a3-1 leading. Two elections happened, most likely started by a returning member before it heard a3-1 (no pre-vote), and a3-1 won again. The design's expectation that a returning follower rejoins the cut-off leader's term from its next heartbeat therefore held only for the result, not the mechanism; service stayed within the campaign bounds.
- Sync and archive wait on this change's dependency `reprobe-pending-raft-reads`, which is not archived: it depends on `harden-live-cohort-campaign-recovery`, which depends on `admit-live-raft-production-cohort`, whose remaining tasks are operator decisions (`cairn sync`: `change_dependency.unsatisfied_dependency`). Every task here is done.
