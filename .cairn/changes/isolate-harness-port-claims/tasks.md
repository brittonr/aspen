## Phase 1: Reproduce

- [x] [serial] Reproduce the race on the base tree with repeated `cargo test -p molten --lib live_reliability::` runs, and measure each cause with scratch tests: reservations of one process starting at the same candidate, and a dropped claim held by a child another thread is spawning. r[molten.testing.reliability_harness_port_lanes]

## Phase 2: Harness ports

- [x] [serial] `support/ports.rs`: a process-wide reservation sequence; `next_start` starts each reservation one lane of 64 candidates after the previous one, on top of the process offset; the scan moves unchanged into `reserve_among(candidates, start)`; `candidates` delegates to `outside(range, ports)`. r[molten.testing.reliability_harness_port_lanes]
- [x] [serial] `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` re-executes the test binary (`--exact`, `--test-threads 1`, `MOLTEN_RELIABILITY_HARNESS_PORT_CHECK`) to run `claim_and_release` alone and requires `test result: ok. 1 passed`; the check keeps its real-cluster assertions and drops and re-claims among ports below the candidate floor, which no cluster is handed. r[molten.testing.reliability_harness_port_lanes]
- [x] [parallel] Tests in `support/ports.rs`: `a_cluster_reserved_after_another_dropped_its_claims_is_handed_none_it_released`, `concurrent_clusters_of_one_process_are_never_handed_a_port_another_released`, `a_reservation_is_never_handed_a_port_another_cluster_holds`; fails-before-fix evidence with the lane disabled. r[molten.testing.reliability_harness_port_lanes]

## Phase 3: Validation

- [ ] [serial] Repository-wide validation: the full `nextest` CI profile, Clippy, Octet, the Tracey check, strict Cairn validation; then review, sync and archive (parent). r[molten.testing.reliability_harness_port_lanes]

## Verification (2026-12-02, isolate-harness-port-claims)

All commands ran through `aremote` on the shared build host unless marked local.

- Base tree (`0f6b4a8fa`), `for i in 1 2 3; do cargo test -p molten --lib live_reliability::; done`: 2 of 3 runs failed, each with 192 passed and 1 failed, `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` at the old `ports.rs:131` ("a dropped claim frees the port"); the other run passed 193.
- Lane disabled (`reservation.wrapping_mul(0)` in `next_start`, which gives every reservation of a process the base tree's start): `cargo test -p molten --lib harness::ports:: -- --skip scratch_` 3 passed, 2 failed: `a_cluster_reserved_after_another_dropped_its_claims_is_handed_none_it_released` (then named `…_is_handed_other_ports`; renamed for Octet's `path_segment_repetition`; released and handed both `{17182, 17184, …, 17198}`) and `concurrent_clusters_of_one_process_are_never_handed_a_port_another_released` (17182 handed to several clusters). A scratch test running the base tree's drop and re-claim 500 times beside eight reserving threads: the re-claim failed 64 times, and a reservation right after a dropped one got the same ports 159 times.
- Scratch test, drop and re-claim among below-floor ports 3 000 times: 0 failures with no spawner; with four threads spawning `true` in a loop, 1 403 failed on the abstract name, 3 on the TCP probe and 6 on the UDP probe.
- Lane fix and below-floor re-claim, check still in-process: `cargo test -p molten --lib live_reliability::` three times: 196, 195 + 1 failed (`ports.rs:176`, "a dropped claim frees the port", among ports no cluster is handed), 196. This is the spawn cause; the check now runs alone.
- Wrapper guard: with `ALONE_TEST` misspelt, `cargo test -p molten --lib harness::ports::a_claimed` failed with "check process ran no check" (the child reported 0 passed); restored.
- Code with the check in its own process, before the Octet rename: `cargo test -p molten --lib harness::ports::`: 5 passed. The same filter 100 times: 0 failures. `cargo test -p molten --lib live_reliability::` five times in a row: 196 passed, 0 failed each time. `cargo nextest run --profile ci -p molten --lib -E 'test(/live_reliability::/)'`: 196 passed (1 slow). An earlier nextest run of the same filter with the default profile (terminate after 60 s; the CI profile allows 180 s), before the check moved to its own process, reported 195 passed and 1 timed out; the output kept did not name the test.
- Octet on that code: 2 `path_segment_repetition` findings in `ports.rs` (`ports_of`, `…_is_handed_other_ports`); renamed to `numbers_of` and `…_is_handed_none_it_released`.
- Final code: `cargo test -p molten --lib harness::ports::`: 5 passed. `cargo test -p molten --lib live_reliability::` three times in a row: 196 passed, 0 failed each time. `cargo nextest run --profile ci -p molten --lib -E 'test(/live_reliability::/)'`: 196 passed (3 slow). `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. `cargo octet check --artifact-dir target/octet`: `Status: clean`.
- The scratch tests were deleted; `git diff` touches only `ports.rs` and this change.
- Local: `cargo fmt --all --check` clean; strict `cairn validate` and `cairn gate proposal|design|tasks isolate-harness-port-claims` pass.
