## Phase 1: Fault mechanism

- [x] [serial] `Mechanism::DiskLoss { endpoint, down_ms }` in `molten-reliability-model-core` (`admit`, generic `heal_limit`), with core tests `disk_loss_of_one_cohort_member_is_admitted_within_the_generic_bounds` and `disk_loss_names_one_member_under_its_own_kind`. r[molten.consensus.live_disk_loss_fault]
- [x] [serial] Campaign: `faults::select` (`disk-loss`/`disk_loss`), `apply` (`KillStop`, then `diskloss::wipe` with `Action::Wipe { pid, paths }` over `faults::raft_namespace(state_root)`), `observe` (process gone and namespace gone), `recover` (`diskloss::rebuild` polls the probe's `rebuild`), `effect_record` (`wipe`, `rebuild`), and the driver's `has_entered_rebuild` gate. Paths confirmed against `fabric_durability` `STORE_FILE`/`SNAPSHOT_DIRECTORY`, `recipe/cohort.rs` `STORAGE_NAMESPACE` and the operator's full-cohort reset. r[molten.testing.live_cohort_disk_loss]
- [x] [serial] Probe surface (none existed): `Response.rebuild` (`RebuildStatus`), `probe::is_rebuilding` (the aggregate health status `rebuilding`) and the sticky `probe::advance`, `Host::rebuild` seeded in `Host::new` and advanced per probe, `probe::advised` sets it on unchallenged probes only. r[molten.consensus.reliability_probe_rebuild]
- [x] [parallel] Dry-run cohort: a member's state-root files, `Wipe`, a start over a deleted store rebuilding for one election (never elected meanwhile), and the probe's `rebuild`. r[molten.testing.live_cohort_disk_loss]
- [x] [parallel] Nickel: `contracts.ncl` `DiskLoss`, `faults.ncl` `disk_loss`, `cohort-campaign.ncl` `disk_loss` (`deployment.disk_loss_node`), authoring fixtures (one accepted, five denied) and the `live-reliability-profiles` flake check. r[molten.consensus.live_disk_loss_fault]

## Phase 2: Evidence and import

- [x] [serial] Intake `rail.rs` (`Wipe::is_namespace_lost`, `NodeEffect::has_lost_state_and_rebuilt`, `disk_loss` class, a wipe refused in any other record), `effect.rs` policy binding, `observationchecks.rs` mechanism `disk-loss`. r[molten.testing.live_disk_loss_evidence]
- [x] [serial] Evidence class `single-member-disk-loss` in `contracts.ncl` `RequiredEvidenceClasses`/`Evidence` and the kernel's `PRODUCTION_EVIDENCE_CLASSES` (parser and decision follow it); CLI harness class list. r[molten.fabric_consistency.production_disk_loss_evidence]

## Phase 3: Declaration

- [x] [serial] `declaration.ncl`: `single-member-disk-loss` in `FailureClasses`, `multi-member-disk-loss` replaces `disk-loss` in `RequiredOutOfModel`, `ForbiddenOutOfModel`; `onix-home-lan-3vm-v1` failure model, out-of-model and non-claims; negative fixtures `negative-declaration-disk-loss-undescribed`, `negative-declaration-multi-member-disk-loss`, `negative-declaration-disk-loss-in-and-out`, `negative-missing-disk-loss-evidence`. r[molten.fabric_consistency.production_disk_loss_evidence]

## Phase 4: Tests and docs

- [x] [parallel] Campaign tests `faulting/disklosstests.rs`; host tests `only_an_unchallenged_probe_reports_the_process_rebuild`, `a_process_reports_rebuilding_while_it_rebuilds_and_rebuilt_for_the_rest_of_its_life`; intake tests in `intake/faults/faulttests.rs`; kernel test `a_policy_without_single_member_disk_loss_evidence_is_denied`; CLI harness `p032` (`campaign --dry-run`) and `p031` (bundle and `verify-policy-evidence`). r[molten.testing.live_cohort_disk_loss] r[molten.testing.live_disk_loss_evidence] r[molten.fabric_consistency.production_disk_loss_evidence]
- [x] [parallel] Docs: `docs/fabric-port-ownership.md` (authoring and mechanism), `docs/distributed-system-fabric.md` (production admission), `docs/live-raft-production-admission.md` (fifteen classes). r[molten.testing.live_cohort_disk_loss]

## Phase 5: Validation

- [ ] [serial] Repository-wide validation, the live cohort disk-loss run on `molten-vm-a1-1`, review, sync and archive (parent). r[molten.testing.live_cohort_disk_loss] r[molten.fabric_consistency.production_disk_loss_evidence]

## Verification (2026-12-02, add-live-disk-loss-campaign)

- Fails before fix (scratch edits, since reverted): the core `admit` treating `DiskLoss` as unchecked, `disk-loss` dropped from `PRODUCTION_EVIDENCE_CLASSES`, intake's `disk_loss` check without `has_lost_state_and_rebuilt`, and `has_entered_rebuild` always true. Results: `disk_loss_of_one_cohort_member_is_admitted_within_the_generic_bounds` FAILED; `a_policy_without_single_member_disk_loss_evidence_is_denied` FAILED; `a_disk_loss_selection_is_admitted_only_for_one_cohort_member_within_the_generic_bounds`, `disk_loss_without_an_observed_wipe_or_rebuild_is_refused`, `a_disk_loss_whose_wipe_or_rebuild_was_not_observed_is_not_evidence` FAILED; cliharness `single_member_disk_loss_runs_bundle_and_verify_as_their_own_evidence_class` and `campaign_refuses_a_malformed_disk_loss_selection_before_any_effect` FAILED.
- Restored: `aremote 'cargo test -p molten-reliability-model-core disk_loss && cargo test -p molten-coordination-core single_member_disk_loss && cargo test -p molten --lib -- disklosstests diskloss disk_loss rebuild reliability::campaign live_reliability::campaign live_reliability::intake service::runtime::routetests && cargo test -p molten --test cliharness -- disk_loss verify_policy_evidence'`: all pass (lib 95 passed, cliharness 4 passed).
- Nickel locally: production-admission `nickel format --check`, typecheck, declaration and synthetic exports, every negative fixture refused for a contract reason, Rust and Nickel class lists equal; authoring fixtures `accepted.disk_loss` exports and the five `denied.disk_loss_*` break their contracts.
- `anix build -L --keep-going .#checks.x86_64-linux.{consensus-production-admission-policy,inherited-tracey-debt,live-reliability-profiles}`: exit 0 (Tracey `dangling=0`, `verdict=pass`).
- `cargo fmt --all --check`: clean. `cairn gate proposal|design|tasks add-live-disk-loss-campaign`: pass. Strict `cairn validate` reports one finding, `change_dependency.unknown_dependency` for `recover-single-member-disk-loss`, which is not in this branch; it clears once that change is integrated.
- After the Octet fixes (named serde defaults, rebuild helpers moved into `probe.rs`, status held on `Host`): `aremote 'cargo test -p molten --lib -- disklosstests diskloss disk_loss routetests live_reliability::campaign live_reliability::intake'` 88 passed; cliharness `disk_loss verify_policy_evidence` 4 passed; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo octet check --artifact-dir target/octet` `Status: clean` (0 findings).
- Not run here: a multi-process harness campaign with a real wipe (the real wipe and rebuild need `recover-single-member-disk-loss`, not on this branch; its own harness scenarios cover them) and the live cohort run (parent).

## Verification (2026-12-02, review fixes)

- Fixes: target binding before any stop (`Action::Identify`, `diskloss::refusal`, `Wipe::refusal`; the dry-run cohort routes in-guest actions by the guest's own ssh address); the wipe bound to the member's admitted `state_root` from `targets.json`; nonzero distinct PIDs; voter-only dry-run quorum; the declaration text; standalone import loads the digest-bound record (`FaultObservation::effect_record`, `intake::is_disk_loss_record`, `observationchecks::validate_disk_loss_record`).
- Fails before fix (scratch edits, since reverted): `refusal` disabled, the namespace taken from the record's own paths, the old `has_new_pid`, and every member counted as a voter: `a_disk_loss_whose_ssh_destination_is_another_member_stops_and_deletes_nothing`, `a_disk_loss_whose_unit_serves_another_state_root_stops_and_deletes_nothing`, `a_rebuilding_member_is_no_voter_in_the_dry_run_quorum` and `disk_loss_binds_the_admitted_state_root_and_both_pids` FAILED (4 of 4). With `validate_disk_loss_record` skipped: `import_judges_a_disk_loss_by_its_loaded_effect_record` FAILED.
- Restored: `aremote 'cargo test -p molten --lib -- disklosstests disklossbindtests diskloss disk_loss live_reliability:: routetests'` 209 passed; cliharness `disk_loss` 3 passed; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo octet check --artifact-dir target/octet` `Status: clean`; `cargo fmt --all --check` clean.
- Open (handed back): bundle content verification for every production evidence class, as a separate change `verify-production-evidence-content`.
