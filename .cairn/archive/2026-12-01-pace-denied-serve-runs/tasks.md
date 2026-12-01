## Phase 1: Hold serve runs that end early and idle

- [x] [serial] `serving::serve_control_with_wait(input, wait)`: hold a run that ended before its tick budget with no ingress delivered, no request processed and not at the stop marker or a shutdown (`ended_early_idle`) until one `tick_interval_ms` after it began; `pacing::wait_for_stop` polls only the stop marker every 100 ms through `ServiceWaitPort` and treats an unreadable marker as absent. `serve_control` calls it with `LiveServiceWait`; the live drain keeps the unheld `serve_control_with_root` (`src/node/daemon/service/{serving,pacing}.rs`). r[molten.node.control_service_denied_run_pacing]
- [x] [parallel] Tests in `src/node/daemon/tests/shutdown/leftover.rs`: `lock_bound_to_another_startup_denies_each_run_after_one_interval` (regression for molten-vm-bd1: two runs, one interval each, one receipt ref, lock kept), `pending_ingress_does_not_end_a_denied_run_wait`, `unparsable_ingress_envelope_holds_a_run_that_failed_on_its_first_tick`, `unreadable_stop_marker_holds_a_run_to_its_interval`, `stop_marker_cuts_a_denied_run_wait_short`, `denied_run_does_not_wait_when_the_stop_marker_exists_at_start`, `run_that_ran_all_its_ticks_is_not_held_to_an_interval`. `loopbacks::control_service_duplicate_lock_denies_before_side_effects` (a pending request does not end the wait) and `supervisors::control_supervisor_policy_recovers_stale_lock_and_bounds_shutdown` (restart-bound denial) move to the fake clock and assert the interval. `clock::serve_paced` calls `serve_control_with_wait`, the entry `serve_control` uses, so every fake-clock serve test exercises it, and the `paced.rs` idle and busy tests check that ticking runs are unchanged. r[molten.node.control_service_denied_run_pacing]
- [x] [parallel] Docs: `docs/nixos-service-module.md` (serve loop step), `docs/technical/operations/node-lifecycle-and-recovery.md` (service denial). r[molten.node.control_service_denied_run_pacing]

## Phase 2: Validation

- [x] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.node.control_service_denied_run_pacing]

## Verification (2026-12-01, pace-denied-serve-runs, first pass)

- Zero-tick hold, hold disabled: `aremote 'cargo test -p molten --lib daemon_core::tests'` 71 passed, 4 failed (the lock regression, the stop-marker wait, the loopbacks and supervisors denials; clock 0 instead of 1000 or 300). Hold restored: 75 passed. Clippy clean, Octet `Status: clean`, `molten-module-eval` built and `inherited-tracey-debt` `verdict=pass`, strict Cairn and the three gates pass.

## Verification (2026-12-01, pace-denied-serve-runs, after review)

Review fixes: the hold now keys on a run that ended before its tick budget without work and not at the stop marker (catching runs that fail on their first tick); `serve_control_with_wait` is the entry `serve_control` calls with the live clock and the tests call with `ManualWait`; new tests for pending ingress, an unparsable envelope and an unreadable stop marker; tests moved to `tests/shutdown/leftover.rs`; docs and spec reworded (any existing lock denies; only a lock denial keeps one receipt ref; restart-bound denials are CLI-only).

- Old zero-tick condition (`ticks == 0 && !has_stopped`) in `ended_early_idle`: `aremote 'cargo test -p molten --lib daemon_core::tests'` 77 passed, 1 failed: `unparsable_ingress_envelope_holds_a_run_that_failed_on_its_first_tick` (clock 0, expected 1000).
- Hold disabled (`ended_early_idle` returning false): 71 passed, 7 failed: the five `leftover::` hold tests, `loopbacks::control_service_duplicate_lock_denies_before_side_effects` and `supervisors::control_supervisor_policy_recovers_stale_lock_and_bounds_shutdown`.
- Final tree: `aremote 'cargo test -p molten --lib daemon_core::tests'`: 78 passed, 0 failed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`.
- `anix build -L .#checks.x86_64-linux.molten-module-eval .#checks.x86_64-linux.inherited-tracey-debt`: built, `verdict=pass`.
- `cairn validate --strict` and `cairn gate proposal|design|tasks pace-denied-serve-runs`: pass.
- Not run: the opt-in `nixos-vm-molten-module` rail (the module is unchanged).

## Verification (2026-12-01, Aspen R4 integration)

On the integrated R4 tree (the five R4 changes merged on `9b6747e17`):

- `cargo fmt --all --check`: clean. Strict `cairn validate` and the proposal, design and tasks gates of every current change: pass.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `aremote 'cargo nextest run --profile ci'`: 2955 passed, 43 skipped.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`: 137 built. `cap-std-store-authority` rejected the ambient `std::fs` calls of the new chunk-store repair tests in `src/chunk/store/layout/tests.rs`. After they moved to `layout/tests/repair.rs` (`650bef04a`), `cap-std-store-authority`, `cap-std-test-workspaces` and `clippy` build, the 8 `blocks::layout` tests pass and Octet stays clean.
- `anix run .#nixos-vm-molten-module`: passed.
