## Phase 1: Reproduce

- [x] [serial] Reproduce the cohort wedge on the unfixed code: `daemon_core::tests::powercuts::a_power_cut_during_the_startup_publication_keeps_the_previous_run_classifiable` and `…_service_lock_publication_leaves_no_lock` cut the record write at the point where the in-place writer has truncated its leaf; with the in-place writer restored (and the seam placed after its truncating open) both fail because the cut leaves the startup receipt and the control-service lock zero-length, the records behind the cohort's `Unexpected(Eof)` denial. r[molten.node.restart_record_publication]

## Phase 2: Publication

- [x] [serial] `DirectoryRoot::publish_new` and `publication::publish_new_regular_file` (synchronized stage linked without replacement) and the dev-only `publication_seam::set_interrupt`/`clear_interrupt` commit-point seam in `crates/molten-node-host/src/node/state{.rs,/authority.rs,/publication.rs}`. r[molten.node.restart_record_publication]
- [x] [serial] `storage::publish_preserves` and `storage::publish_new_preserves` in `src/node/daemon/state/storage.rs`; init records (`lifecycle/bootstrapping.rs`), startup (`lifecycle/running.rs`), current-run binding and observations (`state/tracking.rs`), node lock (`state/leases.rs`), restart and classified health (`records/inspection.rs`, `lifecycle/recovery.rs`), shutdown receipt (`lifecycle/stopping.rs`) published; control-service lock created without replacement (`service/restarts.rs`). Every other `write_preserves` caller stays in place (see the proposal's non-claims). r[molten.node.restart_record_publication]
- [x] [serial] Torn-record diagnostics in `storage::read_preserves`: empty and undecodable records named with their path and length, previous failure classes kept, classification still denies. r[molten.node.restart_record_publication]

## Phase 3: Tests and docs

- [x] [parallel] Node-host publication tests (`publication/tests/interruption.rs`): an interrupted replacement keeps the previous record and leaves a stage the next publication sweeps; an interrupted creation leaves no record; `publish_new` never replaces. r[molten.node.restart_record_publication]
- [x] [parallel] Daemon tests (`src/node/daemon/tests/lifecycle/powercuts.rs`): both power-cut regressions; a second start is still denied while the node lock is held; a second serve run is still denied while the service lock is held; a service lock created meanwhile is never replaced; zero-length node lock, startup and service lock denied as torn; `unrecovered.rs` asserts the undecodable malformed lock and a conflicting lock without the torn diagnostic. r[molten.node.restart_record_publication]
- [x] [parallel] Docs: `docs/node-state-filesystem-authority.md`, `docs/technical/operations/node-lifecycle-and-recovery.md`, `docs/handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md` (operator step for a torn record: move the node root aside whole). r[molten.node.restart_record_publication]

## Phase 3b: Review fixes

- [x] [serial] Publish the `node status` health receipt (`lifecycle/running.rs`) and keep the storage-fault contract: `DirectoryRoot::publish`/`publish_new` (moved to `publication/records.rs`) report a permission-denied open of the lock file, stage or commit as `NodeStateWriteOpenDenied { path, errno }` through `exclusion::lock_leaf_reporting` and the `open_failure` of `publish_staged`; `health_write_error` maps it to `NodeStatusHealthOpenDenied` unchanged. The VM check's setup is unchanged. Tests `a_power_cut_during_the_status_health_publication_keeps_the_previous_run_classifiable`, `status_on_a_read_only_root_still_reports_the_typed_health_open_denial` and `publication::tests::interruption::a_denied_open_reports_the_typed_denial_and_creates_nothing`. r[molten.node.restart_record_publication]
- [x] [serial] `DirectoryRoot::remove_regular_file` synchronizes the parent directory after the unlink (`records::remove_settled_file`, reusing `sync_directory`), covering the node lock, the service lock, the shutdown receipt and the terminal observations. The directory synchronization is not observable in a deterministic test; the existing removal tests cover the behaviour. r[molten.node.restart_record_publication]
- [x] [serial] Supervised serve runs: the service-run receipts (`service/draining.rs` twice, `service/restarts.rs`) are published; `supervision::count_prior_supervised_service_runs` decodes them through `storage::decode_preserves`, naming a torn one. Tests `services::supervisors::a_cut_service_run_receipt_leaves_no_receipt_and_supervised_runs_continue` and `a_torn_service_run_receipt_is_named_when_it_denies_a_supervised_run`. r[molten.node.restart_record_publication]
- [x] [serial] Ingress envelopes (`state/writers.rs`) are published; the tick's ingress scan (`service/ticking.rs`) decodes through `storage::decode_preserves`, naming a torn envelope. A legacy torn envelope still ends the run (non-claim). Test `leftover::a_torn_ingress_envelope_is_named_when_it_ends_the_run`. r[molten.node.restart_record_publication]
- [x] [serial] A no-replace link that meets a lock created at commit time fails with the "already exists" failure and removes its stage (`publication.rs`); test `powercuts::the_service_lock_publication_never_replaces_a_lock_created_at_its_commit`. The earlier race test is renamed `…_created_before_its_check`, and `a_second_start_is_still_denied_while_the_first_run_has_no_shutdown_receipt` replaces the node-lock name it did not depend on. r[molten.node.restart_record_publication]
- [x] [parallel] Handbook torn-root step stops and masks `molten-coordination.service`, `molten-coordination-authority.service` and `molten-coordination-renew.timer` on coordination members until the cohort re-admits the member by resetting all members together; proposal non-claims reworded for incomplete or mixed sets (init, first start, stop); fsync costs recounted in proposal, design and `docs/node-state-filesystem-authority.md`. r[molten.node.restart_record_publication]

## Phase 4: Validation

- [x] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.node.restart_record_publication]

## Verification (2026-12-01, publish-node-state-records-durably)

- Unfixed behaviour (`publish_preserves`/`publish_new_preserves` switched back to `DirectoryRoot::write`, the interrupt seam placed after the in-place writer's truncating open, then both reverted): `aremote 'cargo test -p molten --lib -- daemon_core::tests::powercuts'`: 3 failed, 5 passed. The startup regression found `startup-receipt.preserves` zero-length after the cut, the service-lock regression found a zero-length `service.lock.preserves`, and the race test's serve run succeeded because the in-place write neither takes the publication lock nor refuses an existing lock; the exclusion and torn-diagnostic tests passed, as intended.
- `aremote 'cargo test -p molten-node-host --lib'`: 29 passed, 0 failed (2 new `publication::tests::interruption`).
- `aremote 'cargo test -p molten --lib -- daemon_core::tests'`: 88 passed, 0 failed (8 new `powercuts`, 9 `unrecovered`).
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings (after moving `powercuts.rs` from `tests/shutdown/`, whose eighth file tripped `module_file_count`, to `tests/lifecycle/`).
- `anix build -L .#checks.x86_64-linux.cap-std-store-authority .#checks.x86_64-linux.cap-std-test-workspaces .#checks.x86_64-linux.molten-module-eval .#checks.x86_64-linux.inherited-tracey-debt`: exit 0; tracey `dangling=0`, `verdict=pass`.
- `cargo fmt --all --check`: clean. `cairn validate --strict` and `cairn gate proposal|design|tasks publish-node-state-records-durably`: pass.

## Verification (2026-12-01, review fixes: status health, removals, serve records)

- Unfixed behaviour, each with the old in-place writer restored at one site and the interrupt seam after its truncating open, then reverted: `aremote 'cargo test -p molten --lib -- daemon_core::tests::powercuts::a_power_cut_during_the_status_health'`: failed, `health-receipt.preserves` zero-length after the cut; `aremote 'cargo test -p molten --lib -- daemon_core::tests::supervisors::a_cut_service_run'`: failed, a zero-length service-run receipt left behind.
- `aremote 'cargo test -p molten-node-host --lib'`: 30 passed, 0 failed (3 `publication::tests::interruption`).
- `aremote 'cargo test -p molten --lib -- daemon_core::tests'`: 94 passed, 0 failed (11 `powercuts`, 2 new `supervisors`, 1 new `leftover`). The read-only-root tests ran as uid 1555, so the typed denial was observed rather than skipped.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: exit 0, no findings.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.molten-module-eval`: exit 0.
- VM storage-fault check (`nix/vm-signed-source-check.nix`, not a flake check: exposed only as the opt-in app): `anix run .#nixos-vm-multinode-signed`: exit 0. Its storage fault was observed, not unavailable: `vm-faults/storage-attempt.log` reads `node status health write open denied path=health-receipt.preserves errno=13`, and `storage.receipt.preserves` records decision `deny`, host support `supported`, replay status `denial-observed-before-mutation`. The run used the tree with the health publication and removal syncs, before the serve-record and commit-race fixes, which do not touch the status health path.
- `cargo fmt --all --check`: clean. `cairn validate --strict` and `cairn gate proposal|design|tasks publish-node-state-records-durably`: pass.

## Verification (2026-12-01, Aspen R5 integration and cohort)

- R5 (`b79168877`, this change on R4 `fa29cc29c`): `cargo fmt --all --check` clean; strict `cairn validate` passes; `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings; `aremote 'cargo nextest run --profile ci'`: 2969 passed, 43 skipped.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`: 137 built. `inherited-tracey-debt` reported `stale_baseline: molten.testing.nixos_vm_fault_injection.storage_state_faults`, which this change covers. The baseline moved to 792 covered and a 2,468-entry debt list (`b79168877`), and the check passes. `anix run .#nixos-vm-molten-module` and `anix run .#nixos-vm-multinode-signed` passed; the signed check observed the typed health-receipt denial.
- Production cohort `onix-home-lan-3vm-v1` at R5: `r5-20261201-vm-power-loss` is `bounded-live-valid`. Its power cut came right after the `vm-reboot` run had restarted molten-vm-bd1's node, the timing that left R4's lock records empty and denied every start. At R5 the node was classified and restarted, and the member recovered.
