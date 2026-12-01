## Phase 1: Core admission

- [x] [serial] `crates/molten-reliability-model-core/src/fault.rs`: `Mechanism::ProcessRestart` gains `snapshot_catch_up` (default false, omitted when false) and `Mechanism::is_snapshot_catch_up`; `MAX_CATCH_UP_HEAL_DEADLINE_MS` (= `profile::MAX_RECOVERY_TIMEOUT_MS`) and `heal_limit` give the catch-up restart its heal cap, VM outages theirs and every other fault the generic 120 s; a restart's `down_ms` stays within 120 s. `SNAPSHOT_THRESHOLD_ENTRIES`, `catch_up_writes` and `admit_plan` (`catch-up-below-snapshot-threshold`) hold the shared plan rule. r[molten.consensus.live_catch_up_heal_deadline]
- [x] [parallel] Core tests in `src/tests/mod.rs` (`whole_fault_phase`): `only_a_catch_up_restart_may_declare_a_heal_deadline_beyond_the_generic_bound`, `a_catch_up_restart_keeps_every_other_bound`, `a_catch_up_restart_holds_its_member_within_the_generic_bound` (also a plain restart's hold), `only_writes_a_down_member_misses_count_against_the_snapshot_threshold` (synthetic plan: 2,049 admitted, 2,048 refused; control-phase writes, fault-phase reads and final reads not counted), `catch_up_is_carried_by_a_process_restart_only_and_omitted_when_false`; `tests/fault.rs` `vm_outage_heal_deadline_may_reach_the_reboot_cap` (renamed). r[molten.consensus.live_catch_up_heal_deadline]

## Phase 2: Campaign

- [x] [serial] `src/reliability/campaign/admission/config.rs`: `Scenario::Workload` holds only `fault`; `admit_workload_fault` applies `fault::admit` and, for a catch-up restart only, `fault::admit_plan` to the generated plan; `execution/driver.rs` applies `fault::admit_plan` again before any effect and names the write count in its denial; `execution/workload.rs` no longer owns the threshold; `faulting/faults.rs` and every test that builds a restart name the new field; `src/reliability/model/fault.rs` re-exports the shared rule. r[molten.consensus.live_catch_up_heal_deadline]
- [x] [parallel] Tests: `admission/configtests.rs` `a_whole_fault_phase_heal_deadline_is_admitted_for_the_catch_up_restart_only` (also refuses a scenario-level flag) and `a_catch_up_restart_needs_more_fault_phase_writes_than_the_snapshot_threshold`; `service/recipe/tests.rs` `the_campaign_snapshot_threshold_is_the_node_threshold` (the recipe's `RELIABILITY_SNAPSHOT_THRESHOLD_ENTRIES`, now `pub(super)`, equals `fault::SNAPSHOT_THRESHOLD_ENTRIES`); `execution/drivertests.rs` `driver_refuses_a_catch_up_restart_over_a_short_plan_before_any_effect`; `testsupport::long_register` is shared. r[molten.consensus.live_catch_up_heal_deadline]

## Phase 3: Importer

- [x] [serial] `evidence/observationchecks.rs` `validate_faults`: after `fault::admit`, `fault::admit_plan` over `expected.plan`, denying `Fault`. r[molten.consensus.live_catch_up_heal_deadline]
- [x] [parallel] Tests in `src/reliability/import/evidence/catchuptests.rs` (`tests::outage`) over the R4 catch-up fixture (`support::catch_up_profile`): `catch_up_restart_down_for_the_whole_fault_phase_imports` (620 s and the cap), `catch_up_disruption_beyond_its_declared_deadline_is_denied`, `catch_up_restart_keeps_the_generic_recovery_and_hold_bounds` (recovery and `down_ms` 120,001), `catch_up_restart_over_a_plan_below_the_snapshot_threshold_is_denied` (write weight 1; a plain restart over it imports), `plain_restart_keeps_the_generic_heal_deadline`, `nickel_states_the_catch_up_heal_cap_and_the_cohort_declares_it`. r[molten.consensus.live_catch_up_heal_deadline]

## Phase 4: Nickel, checks and docs

- [x] [serial] `config/live-reliability/contracts.ncl`: `CatchUpMilliseconds` and `SnapshotCatchUp`; `faults.ncl`: `snapshot_catch_up`; `cohort-campaign.ncl`: the catch-up selection uses it with `catch_up_bounds` (heal 3,600,000 ms, generic recovery, stability and final-read bounds) and the scenario-level flag is gone; `catch-up.ncl` names the pairing. r[molten.consensus.live_catch_up_heal_deadline]
- [x] [parallel] `fixtures/fault-authoring.ncl`: accepted `snapshot_catch_up`; denied `restart_catch_up_heal`, `restart_catch_up_mark`, `catch_up_over_heal`, `catch_up_unmarked`, `catch_up_long_recovery`, `catch_up_outside_cohort`, `catch_up_over_down`, `catch_up_long_down`. `flake.nix` `checks.live-reliability-profiles` runs the new denials and asserts the exported catch-up selection's deadline and mark and the plain restart's 120 s. r[molten.consensus.live_catch_up_heal_deadline]
- [x] [parallel] `docs/fabric-port-ownership.md`: the catch-up restart, its cap and the authoring function. r[molten.consensus.live_catch_up_heal_deadline]

## Phase 5: Validation

- [x] [serial] Repository-wide validation, the cohort snapshot catch-up rerun and its import, review, sync and archive (parent). r[molten.consensus.live_catch_up_heal_deadline]

## Verification (2026-12-01, CatchUpBounds, base `b79168877`)

- Before the fix: with `heal_limit` returning `MAX_FAULT_BOUND_MS` for the catch-up restart, `aremote 'cargo test -p molten-reliability-model-core catchup'` (the core tests then lived in `tests/catchup.rs`, module `tests::catchup`; they are now `tests::whole_fault_phase`) failed `only_a_catch_up_restart_may_declare_a_heal_deadline_beyond_the_generic_bound` and `a_catch_up_restart_keeps_every_other_bound`, and `aremote 'cargo test -p molten --lib -- catch_up whole_fault_phase'` failed `catch_up_restart_down_for_the_whole_fault_phase_imports` and `a_whole_fault_phase_heal_deadline_is_admitted_for_the_catch_up_restart_only` (10 passed, 2 failed). The base revision's Nickel files export the catch-up selection with `heal_deadline_ms` 120000 and no mark, so the new `checks.live-reliability-profiles` assertions fail there, and the accepted `snapshot_catch_up` fixture does not evaluate.
- `aremote 'cargo test -p molten-reliability-model-core'`: 27 passed.
- `aremote 'cargo test -p molten --lib live_reliability::'`: 189 passed. One earlier run failed `service::harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops`, the port-claim flake recorded under `align-live-evidence-import-bounds`; it passed on the rerun.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean.
- `anix build -L .#checks.x86_64-linux.live-reliability-profiles .#checks.x86_64-linux.inherited-tracey-debt`: built; 19 denials, `verdict=pass`, no inherited debt entry newly covered (`uncovered` = `baseline_entries` = 2468).
- `cairn validate --strict` and `cairn gate proposal|design|tasks admit-snapshot-catch-up-heal-deadline`: pass.
- Not run: the full `nextest` CI profile and the cohort catch-up rerun, left to the final validation task.

## Verification (2026-12-01, CatchUpBounds, review fixes)

Review fixes: the snapshot-threshold rule moved into core (`fault::SNAPSHOT_THRESHOLD_ENTRIES`, `catch_up_writes`, `admit_plan`) and is applied by campaign admission, the driver and the importer; a restart's `down_ms` is capped at 120 s; three more Nickel denials; an import case with a 120,001 ms recovery deadline; the cap is `profile::MAX_RECOVERY_TIMEOUT_MS`; `Scenario::Workload { fault }`; the VM-outage test renamed; design wording and the R3-speed risk; docs reflowed.

- Before the fix: with `admit_plan` admitting any plan with at least one fault-phase write and the `down_ms` guard disabled, `aremote 'cargo test -p molten-reliability-model-core whole_fault_phase'` failed `a_catch_up_restart_holds_its_member_within_the_generic_bound` (3 passed, 1 failed), and `aremote 'cargo test -p molten --lib -- catch_up whole_fault_phase driver_refuses'` failed `a_catch_up_restart_needs_more_fault_phase_writes_than_the_snapshot_threshold`, `driver_refuses_a_catch_up_restart_over_a_short_plan_before_any_effect`, `catch_up_restart_over_a_plan_below_the_snapshot_threshold_is_denied` and `catch_up_restart_keeps_the_generic_recovery_and_hold_bounds` (9 passed, 4 failed).
- `aremote 'cargo test -p molten-reliability-model-core'`: 28 passed.
- `aremote 'cargo test -p molten --lib live_reliability::'`: 191 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean.
- `anix build -L .#checks.x86_64-linux.live-reliability-profiles .#checks.x86_64-linux.inherited-tracey-debt`: built; 22 denials, `verdict=pass`, `uncovered` = `baseline_entries` = 2468.
- `cairn validate --strict` and `cairn gate proposal|design|tasks admit-snapshot-catch-up-heal-deadline`: pass.

## Verification (2026-12-01, CatchUpBounds, re-review nits)

Nits: campaign admission generates the plan only for a catch-up restart; the driver's denial names the fault-phase write count (`fault:catch-up-below-snapshot-threshold:<writes>`); a synthetic-plan boundary test replaces the `as_str` assert; a parity test ties `SNAPSHOT_THRESHOLD_ENTRIES` to the recipe; design notes the `invalid-fault-bound` outcome for a plain restart's over-bound hold. The parity test first read `service/recipe/node.rs` as text; the parent replaced it with `service/recipe/tests.rs` `the_campaign_snapshot_threshold_is_the_node_threshold`, which compares the constants (the recipe's is now `pub(super)`).

- `aremote 'cargo test -p molten-reliability-model-core'`: 29 passed.
- `aremote 'cargo test -p molten --lib live_reliability::'`: 192 passed (with the textual parity test, since replaced; see the next section).
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean.
- `cairn validate --strict` and `cairn gate proposal|design|tasks admit-snapshot-catch-up-heal-deadline`: pass.

## Verification (2026-12-01, parent, parity test)

- `aremote 'cargo test -p molten --lib live_reliability::'` with the constant-comparison test under its first name: 191 passed, 1 failed. The failure was `service::harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops`, which this change does not touch. Under `cargo test` every harness cluster in one process starts its port scan at the same candidate, so another cluster can claim the port the test has just released before the test claims it again; nextest runs each test in its own process, with a different start. Run alone it passed (below).
- Octet then reported one `path_segment_repetition` warning on the test name, so the test is now `the_campaign_snapshot_threshold_is_the_node_threshold`.
- `aremote 'cargo test -p molten --lib -- live_reliability::service::recipe::tests::the_campaign_snapshot_threshold_is_the_node_threshold live_reliability::service::harness::ports'`: 3 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `cargo fmt --all --check`: clean.

## Verification (2026-12-01, R6 integration `249e20feb`)

R6 is this change and `fail-fast-leader-without-quorum` on R5, with the archives of `bound-stopped-peer-send-rounds` and `publish-node-state-records-durably`.

- `aremote 'cargo nextest run --profile ci'`: 2979 passed, 43 skipped.
- `aremote 'cargo octet check --artifact-dir target/octet'` and `aremote 'cargo octet check -p molten --artifact-dir target/octet-lib -- --lib'`: `Status: clean`, 0 findings each.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`, including `live-reliability-profiles`, `clippy` and `inherited-tracey-debt`: all built. `anix run .#nixos-vm-molten-module` and `anix run .#nixos-vm-multinode-signed`: exit 0.
- `cargo fmt --all --check` and strict `cairn validate`: pass.
- The startup source binding `molten-node-source-binding-v2` (`binding.json` `blake3:21de9e4b…09`, executable `blake3:3a2e1840…79`) and its attestation were built on leviathan and signed with `molten-source-signer-1`.

## Verification (2026-12-01, production cohort `onix-home-lan-3vm-v1` at R6)

- `r6-20261201-snapshot-catch-up` (R6 `249e20feb`, catch-up workload from onix-core `c1d865b1`, selection `3eac9215`): bounded-live-valid, checker valid, so the import accepted it. At R3 it was denied as `Bounds`, at R5 as `Fault`.
- The restart's fault declared `snapshot_catch_up` with a 3,600,000 ms heal deadline. molten-vm-bd1 stayed down for the whole 668 s fault phase (R5: 620 s), and all members were ready 47 s after the heal.
- In the fault phase 1,713 writes succeeded at p50 797 ms and p90 1,324 ms, and 129 reads at p50 382 ms. In the control phase writes took p50 603 ms.
