## Phase 1: Class table

- [x] [serial] `campaign::classes`: `RunKind` (workload mechanism via `RunKind::of_mechanism`, snapshot catch-up its own kind, four non-workload scenarios) and `CLASS_RUN_KINDS`, the operator's R6 mapping (`make-inputs.py`) plus `single-member-disk-loss` → `disk-loss`, in `PRODUCTION_EVIDENCE_CLASSES` order. r[molten.fabric_consistency.production_evidence_classes]

## Phase 2: Content verification

- [x] [serial] `bundle.rs`: `digested` keeps each run's bytes by path inside `<run_id>/` (`bundledigest.rs`, `run-path`), `judged` runs `content::check` per run; `assemble` digests then judges, `verify` compares digests before judging. The summary check moved to `content.rs` unchanged. r[molten.fabric_consistency.production_evidence_content]
- [x] [serial] `content.rs`: a run needs its campaign `summary.json` (`run-summary-missing`) classified `bounded-live-valid` (`summary-classification`) with a known scenario (`summary-scenario`), and a kind its class admits (`run-kind-inadmissible`). r[molten.fabric_consistency.production_evidence_content] r[molten.fabric_consistency.production_evidence_classes]
- [x] [serial] `contentworkload.rs`: rebuild `intake::Campaign` and `Operator` from `live-reliability/` and `import-inputs/`, rail run and environment (`run-identity`, `run-environment`), `intake::convert` (`run-intake`), signed readiness on the bundle binding (`run-binding`), `evidence::import` with the retained report (`run-import`) to `bounded-valid` (`run-not-bounded-valid`). r[molten.fabric_consistency.production_evidence_content]
- [x] [serial] `contenttranscripts.rs`: `replay::validate`, `membership::validate`, `runbook::validate` over one static-voter cohort the transcript observed (`run-transcript`); `soak::evaluate` against the declared bounds equals the retained report over the whole cohort (`run-soak`). `soak::Report`, `HostReport` and `sampler::Soak` derive `Deserialize`; `config::VOTER_COUNTS` is public. r[molten.fabric_consistency.production_evidence_content]
- [x] [parallel] `verify-policy-evidence` re-verifies every bundle through `bundle::verify`, so it applies the same content checks; its doc and marker say so (`bundling.rs`). r[molten.fabric_consistency.production_evidence_content]

## Phase 3: Fixtures and tests

- [x] [serial] `contentfixtures.rs`: workload runs from the intake's synthetic campaign (`Scenario::retained_as` sets run, environment and the binding members sign readiness on, via `evidenceproof::tests::fixture_bound`), and replay, membership-probe, runbook and soak runs; `committed_cli_fixtures_are_the_generated_runs` checks `tests/fixtures/production-evidence/` byte for byte (regenerate with `MOLTEN_BLESS_PRODUCTION_EVIDENCE=1`). r[molten.fabric_consistency.production_evidence_content]
- [x] [parallel] Unit tests `contenttests.rs`: `every_production_class_admits_a_kind_a_campaign_produces`, `workload_runs_reimport_as_bounded_valid_evidence_of_their_classes`, `non_workload_runs_rejudge_their_transcripts_and_soak`, `a_valid_run_of_a_kind_its_class_does_not_admit_is_refused`, `metadata_only_and_summary_less_runs_are_refused`, `a_workload_run_on_another_binding_environment_or_run_is_refused`, `a_workload_run_whose_intake_or_import_does_not_hold_is_refused`, `transcripts_that_do_not_validate_are_refused`, `a_soak_is_rejudged_against_its_declared_bounds`; `bundletests.rs`/`bundlelimittests.rs`/`coveragetests.rs` rebuilt on real runs, with `paths_are_relative_normalized_bounded_and_inside_their_run` and `verify_recomputes_digests_requires_canonical_order_and_rejudges` (tampered artifact → `digest`). r[molten.fabric_consistency.production_evidence_content] r[molten.fabric_consistency.production_evidence_classes]
- [x] [parallel] CLI harness: `p031` `admission_bundle` and the disk-loss test bundle the committed fixture runs; `p033` `evidence_bundles_rejudge_every_non_workload_scenario`, `evidence_bundle_refuses_runs_whose_content_does_not_prove_the_class`, `verify_policy_evidence_refuses_a_bundle_whose_run_is_only_its_summary`. r[molten.fabric_consistency.production_evidence_content]

## Phase 4: Docs

- [x] [parallel] `docs/live-raft-production-admission.md` (what a bundle must contain, the class table, steps 4 and the evidence binding), `docs/distributed-system-fabric.md`, `docs/fabric-port-ownership.md`. r[molten.fabric_consistency.production_evidence_content]

## Phase 5: Validation

- [ ] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.fabric_consistency.production_evidence_content] r[molten.fabric_consistency.production_evidence_classes]

## Verification (2026-12-03, verify-production-evidence-content)

- Fails before fix (scratch edits, each reverted; `aremote 'cargo test -p molten --lib -- live_reliability::campaign'`, cycles 1–2 also `cargo test -p molten --test cliharness -- verify_policy_evidence single_member_disk_loss evidence_bundle`):
  - Old behaviour (`judged` a no-op, no `run-path` check): 11 lib tests FAILED (every `contenttests` negative, `bundletests::verify_recomputes_digests_requires_canonical_order_and_rejudges`, `limits::{entries,run_ids,artifacts,paths}`) and 4 cliharness tests FAILED (`evidence_bundle_refuses_runs_whose_content_does_not_prove_the_class`, `verify_policy_evidence_refuses_a_bundle_whose_run_is_only_its_summary`, `evidence_bundles_rejudge_every_non_workload_scenario`, `single_member_disk_loss_runs_bundle_and_verify_as_their_own_evidence_class`).
  - Class admissibility and soak re-evaluation disabled: `a_valid_run_of_a_kind_its_class_does_not_admit_is_refused`, `a_soak_is_rejudged_against_its_declared_bounds`, `verify_recomputes_…_and_rejudges` FAILED, plus 3 cliharness tests.
  - Readiness binding and the three transcript validators disabled: `a_workload_run_on_another_binding_…`, `transcripts_that_do_not_validate_are_refused` FAILED.
  - Run identity, rail environment and the `bounded-valid` status disabled: `a_run_whose_content_names_another_run_is_refused` (line 146), `a_workload_run_on_another_binding_or_environment_is_refused` (line 137), `a_workload_run_whose_intake_or_import_does_not_hold_is_refused` (line 182) FAILED.
- Restored: `aremote 'cargo test -p molten --lib -- live_reliability::campaign live_reliability::intake live_reliability::evidenceproof'` 105 passed; `live_reliability::campaign` 71 passed; cliharness `verify_policy_evidence single_member_disk_loss evidence_bundle production_policy` 7 passed.
- `anix build -L --keep-going .#checks.x86_64-linux.{consensus-production-admission-policy,inherited-tracey-debt}`: exit 0 (Tracey `dangling=0`, `verdict=pass`).
- `cairn validate --strict`: no findings; `cairn gate proposal|design|tasks verify-production-evidence-content`: PASS. `cargo fmt --all --check`: clean.
- Not end to end: the `snapshot-catch-up` class (a catch-up fixture needs a plan over the 2048-entry snapshot threshold); its kind mapping is unit-tested.
- Lint fixes (no behaviour change): `content*.rs` moved to `campaign/content/` (directory file count), every crate-local `use` replaced by a type alias or full path, iterative fixture walkers with the 64-artifact bound, case-type aliases for Clippy, `is_blessing`, `tree`, an iterator-built bundle input and digest entry.
- After them: `aremote 'cargo test -p molten --lib -- live_reliability::'` 223 passed; cliharness `verify_policy_evidence single_member_disk_loss evidence_bundle production_policy` 7 passed; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo octet check --artifact-dir target/octet` `Status: clean`, 0 findings; `cargo nextest run --profile ci --workspace` 5123 passed, 43 skipped, no failure or timeout; `cargo fmt --all --check` clean.
- Decision (Main, 2026-12-03): non-workload runs are admitted with environment and binding resting on the summary, stated as a non-claim in `design.md`, the spec delta and `docs/live-raft-production-admission.md`.
- Cairn after the edits: strict `cairn validate` no findings; `cairn gate proposal|design|tasks verify-production-evidence-content` PASS.
