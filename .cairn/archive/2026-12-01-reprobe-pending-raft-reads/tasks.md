## Phase 1: Raft core

- [x] [serial] Send every pending current-term read's `ReadProbe` again from `election::handle_heartbeat_timeout`, to the voters that have not acknowledged it, within the effects the appends and the timer leave (`client::reprobe_pending_reads`, shared `read_probe` builder). r[molten.consensus.raft_pending_read_reprobe]
- [x] [parallel] Core tests: a read whose probes were lost is probed again, completes and frees its ref, and a heartbeat with no pending read sends no probe (`tests/steps/pending.rs`); re-probes fill exactly the minimum bound's spare effects in request-ref order (`tests/steps/pending.rs`); a five-voter read is probed again only to the voters that have not acknowledged it (`tests/steps/quintet.rs`). r[molten.consensus.raft_pending_read_reprobe]

## Phase 2: Reliability host

- [x] [serial] Count recoveries in `Host::recovery_rounds` and name each recovery's samples `recovery-{round}-sample-{n}` through `recovery::sample_operation` (`src/reliability/service/host/{recovery,runtime}.rs`). r[molten.consensus.reliability_recovery_read_refs]
- [x] [parallel] Unit test `runtime/readreftests.rs`: three rounds of three samples derive nine distinct request refs (`operation::request_ref`); it fails when the round is dropped from the sample id. r[molten.consensus.reliability_recovery_read_refs]
- [x] [parallel] Harness scenario `scenarios/majority.rs` with `Session::{recover,recovered}`: node A (100 ms tick) leads, both slower followers stop, a recovery through node A during the outage is not answered ready, the followers restart, and recovery through node A answers ready in its original term. It fails on the unfixed tree and passes with either fix, so it proves the wedge is gone, not which fix removed it. r[molten.consensus.raft_pending_read_reprobe] r[molten.consensus.reliability_recovery_read_refs]

## Phase 3: VM check and docs

- [x] [serial] `nix/vm-molten-coordination.nix`: pick the leader from unchallenged probes' advisory `leader_id` (newline-framed requests), lose and regain quorum with the leader as the survivor, then with a follower (the other follower stops before the leader, so the survivor cannot lead). r[molten.consensus.raft_pending_read_reprobe]
- [x] [parallel] Map the heartbeat re-probe to `SendReadProbe` in `docs/raft-tla.md` and describe it under protocol liveness in `docs/distributed-system-fabric.md`. r[molten.consensus.raft_pending_read_reprobe] r[molten.consensus.reliability_recovery_read_refs]

## Phase 4: Validation

- [x] [serial] Run the new tests before and after the fix, the `molten-raft-core` suite, the full `nextest` CI profile, Clippy, Octet, the Tracey check, `checks.nixos-vm-molten-coordination` and strict Cairn validation; then sync and archive. r[molten.consensus.raft_pending_read_reprobe] r[molten.consensus.reliability_recovery_read_refs]

## Verification (2026-12-01, R3 at `936111363`)

- Before the fix (the new tests on `d85a43296`): the three core re-probe tests fail (no repeated probe; 3 effects instead of 6), and `harness::majority` fails after 60 s with `recovery-quorum-currentness-unavailable`, the VM symptom.
- `aremote 'cargo test -p molten-raft-core'`: 78 passed. `aremote 'cargo test -p molten --lib -- readreftests harness::majority'`: 2 passed (the scenario in about 10 s).
- `aremote 'cargo nextest run --profile ci'` on the integrated tree: 2910 passed, 43 skipped.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.{nixos-vm-molten-coordination,molten-module-eval,consensus-production-admission-policy,live-reliability-profiles,inherited-tracey-debt,doc-links}`: all built; the VM script finished in 98 s. The surviving leader lost readiness after 31 s (its recovery read waited out its deadline) and regained it after the followers restarted; the surviving follower lost it after 2 s and regained it.
- `cairn validate --strict` and `cairn gate proposal|design|tasks reprobe-pending-raft-reads`: pass.
- Review (ReviewReadReprobe): one blocker (unframed VM probe request) and the should-fix (a unit test for per-round refs) are fixed; the survivor order and the rationale are corrected.

## Verification (2026-12-01, Aspen R6, parent)

- On `molten` `5e99a6778`: `aremote 'cargo test -p molten-raft-core'` 83 passed; `aremote 'cargo nextest run --profile ci'` 2979 passed, 43 skipped; Clippy clean; Octet `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.nixos-vm-molten-coordination` on that tree: built, and the VM script finished in 78 s.
- On the production cohort at R6, `r6-20261201-majority-stop` and `r6-20261201-majority-stop-leader-survivor` were `bounded-live-valid`: after the outage every member was ready within 13 s of the heal, and no recovery waited out its deadline.
