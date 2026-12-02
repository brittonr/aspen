## Why

The production-readiness review for `onix-home-lan-3vm-v1` (risk 9) found that `harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` races under `cargo test`. It failed in `cargo test -p molten --lib live_reliability::` runs on the shared build host (recorded in the archived `align-live-evidence-import-bounds`, `bound-stopped-peer-send-rounds` and `harden-live-cohort-campaign-recovery`), and passed alone and under nextest. A test that fails at random hides real failures in the suite the live Raft evidence depends on.

The causes are in `src/reliability/service/harness/support/ports.rs` and in the test:

- **Same start.** `reserve_sockets` scans the candidate ports (outside the kernel's ephemeral range, at or above 10 000) from `process * START_STRIDE mod n`. Every cluster of one process, the threads of `cargo test`, therefore starts its scan at the same candidate. A cluster that drops its claims releases exactly the ports the next reservation of the process tries first, so the test, which drops its claim and then claims the same port again, loses the port to any cluster that reserves in between. Under nextest each test runs in its own process, so the starts differ.
- **Spawned children hold dropped claims.** A process that another thread spawns gets a copy of every descriptor open at that moment and keeps it until it executes, so a claim the test drops while another test starts a host process stays bound for that long. With four threads spawning `true` in a loop, 1 403 of 3 000 re-claims of a just-dropped claim failed on the abstract name (3 on the TCP probe, 6 on UDP); with no spawner, 0. The harness scenarios under the `cargo test` filter start and restart many host processes. With the lane fix and the below-floor re-claim but not yet the separate process, one of three full runs still failed at the re-claim.

## What Changes

- **Distinct starts:** each reservation of a process takes the next value of a process-wide atomic sequence and starts its scan one lane of 64 candidates after the previous reservation (`next_start`). Concurrent clusters of one process start apart, and a cluster is not handed the ports another cluster of the process just released. The process offset (`process * START_STRIDE`) still spreads processes apart. The scan itself moves into `reserve_among(candidates, start)`.
- **A robust test:** `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` runs its check in the test binary re-executed with one test thread and no other test (`--exact`), so no thread of that process spawns a child between the drop and the re-claim; the outer test requires the child to pass exactly one test. The check still verifies a real cluster's ports (distinct, outside the ephemeral range, held against a second claim). It checks drop and re-claim on a cluster reserved with the same `reserve_among` among ports below the candidate floor (4 096 to 9 999, outside the ephemeral range), which no cluster is ever handed, so no cluster of any process can take the port between the drop and the re-claim.
- **Tests:** a cluster reserved after another dropped its claims is handed other ports; concurrent clusters of one process are never handed a port another released; a reservation among held ports is denied from every start.

## Impact

- **Files**: `src/reliability/service/harness/support/ports.rs`; the delta spec `specs/testing-harness/spec.md`.
- **Testing**: the reliability harness tests under `cargo test -p molten --lib live_reliability::` (three runs in a row) and under nextest; the new tests fail with the lane disabled; Clippy, Octet, `cargo fmt`; strict Cairn validation and the three gates.
- **Behaviour**: test-only. The harness module is compiled only for tests on Linux; no production code, wire, durable state or evidence format changes.
- **Rollout**: none.
- **Non-claims**:
  - Processes are still spread only by their process ids. Two concurrent harness processes can scan overlapping candidates; their claims keep them apart, as before.
  - A process that starts more than `candidates / 64` reservations (426 with the default ephemeral range) reuses lanes.
  - The below-floor ports protect the re-claim from harness clusters only. A program outside the harness that binds a fixed port could still take one, as it could any candidate.
  - A dropped claim, and a probe socket, can still stay bound for a moment in a child another thread is spawning; reservations skip such a port. Only the test is isolated from it.
