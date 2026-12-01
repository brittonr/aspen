## Phase 1: Core caps

- [x] [serial] Export `MAX_EVIDENCE_EVENTS`, `MAX_EVIDENCE_BYTES`, `MAX_RECOVERY_TIMEOUT_MS` and `MAX_ENDPOINTS` from `crates/molten-reliability-model-core/src/profile.rs` and use them in `admit`; core test `tests::caps::admission_accepts_each_exported_limit_and_denies_one_more` (`tests/mod.rs`) admits each cap and denies one more. r[molten.testing.live_reliability_import_bounds]

## Phase 2: Importer

- [x] [serial] `evidence/checks.rs`: check the absolute envelope derived from the caps first (`Bounds`), then the per-run bounds against the admitted profile (`Identity`, unchanged); `evidenceproof.rs` endpoint cap from `MAX_ENDPOINTS`. r[molten.testing.live_reliability_import_bounds]
- [x] [serial] `checker.rs`: `Admitted::is_admissible` caps `max_bytes` at `MAX_EVIDENCE_BYTES`; `run` uses it. r[molten.testing.live_reliability_import_bounds]
- [x] [serial] `evidence/reportchecks.rs`: the reference report must fit the witness bound; `evidence.rs`: pure `max_input_bytes` and `max_document_bytes`. r[molten.testing.live_reliability_import_bounds]
- [x] [serial] Review fix: `checker::canonical_value_within` takes a value budget (`canonical_value`/`canonical_ref` keep 100,000); `evidence::EVIDENCE_VALUE_BUDGET` (`MAX_EVIDENCE_EVENTS` × 29 + 65,536, derived in its comment) serves `evidence::document_ref` in the checker runner, report checks and intake (`intake/identity.rs`) and the receipt projection. r[molten.testing.live_reliability_import_bounds]
- [x] [parallel] Tests in `evidence/boundstests.rs`: `catch_up_workload_imports_as_bounded_valid`, `profile_at_every_admission_cap_imports`, `values_beyond_admission_caps_are_denied`, `per_run_bound_above_the_admitted_profile_denies_identity`, `reference_report_stays_within_the_witness_bound`, `catch_up_with_two_full_witness_reports_imports` (both reports carry 3,072 witness steps), `input_limits_hold_the_pretty_witnessed_catch_up_observation`, `checker_byte_cap_is_the_profile_byte_cap`, `nickel_profile_contract_states_the_rust_admission_caps` (scoped to the `RegisterProfile` contract text); `evidence/support.rs` gains `fixture_for` and `catch_up_profile`. r[molten.testing.live_reliability_import_bounds]

## Phase 3: CLI shell

- [x] [serial] `src/cli/ops/reliability/{mod,importing,intake}.rs`: `read_bounded`; `import` admits the expected profile before reading `observed.json` under `max_input_bytes`; `intake` admits `product-profile.json` before reading `history.json` and each report under `max_document_bytes`, and keeps at most two documents' worth of reports; `check` denies an inadmissible checker (`checker-admission`), then bounds `--history` by `max_document_bytes` of its `max_bytes`; `checked` takes admitted checker configurations, so `campaigns/livecohort.rs` reads its own. r[molten.testing.live_reliability_import_bounds]
- [x] [parallel] Tests in `importing.rs`: `observed_input_is_read_under_its_profile_bound` and `intake_reads_a_retained_history_under_its_profile_bound` (a 17 MiB input accepted under the catch-up profile, denied under a 1 MiB profile), `intake_keeps_at_most_two_reports_worth_of_bytes`. r[molten.testing.live_reliability_import_bounds]

## Phase 4: Docs

- [x] [parallel] `docs/fabric-port-ownership.md`: the importer's caps, the outcome split, the value budget and the CLI input and document bounds. r[molten.testing.live_reliability_import_bounds]

## Phase 5: Validation

- [x] [serial] Run the focused tests before and after the fix, the full `nextest` CI profile, Clippy, Octet, the Tracey check, `checks.live-reliability-profiles` and strict Cairn validation; then sync and archive. r[molten.testing.live_reliability_import_bounds]

## Verification (2026-12-01, EvidenceBounds, base `9b6747e17`)

- Before the fix: with the importer envelope set back to 4,096 events, 8 MiB and 120 s, `catch_up_workload_imports_as_bounded_valid` and `profile_at_every_admission_cap_imports` fail at the import (`Bounds`). With the CLI bound clamped back to the 16 MiB frame, both CLI tests fail (`input-frame-bound`; `campaign history.json is not a bounded regular file`).
- `aremote 'cargo test -p molten-reliability-model-core'`: 24 passed.
- `aremote 'cargo test -p molten --lib live_reliability::'`: 177 passed; after the Octet renames, `aremote 'cargo test -p molten --lib live_reliability::evidence::tests::bounds'`: 8 passed.
- `aremote 'cargo test -p molten --bin molten importing::tests'`: 2 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean.
- `cairn validate --strict` and `cairn gate proposal|design|tasks align-live-evidence-import-bounds`: pass.
- Not run: the full `nextest` CI profile, the Tracey check and `checks.live-reliability-profiles` (no Nickel file changed), left to the final validation task.

## Verification (2026-12-01, EvidenceBounds, review fixes)

- Before the fix: with `EVIDENCE_VALUE_BUDGET` set back to 100,000, `catch_up_with_two_full_witness_reports_imports` fails at the import (`Bounds`); the test also asserts that the default-budget `canonical_value` cannot project that observation.
- `aremote 'cargo test -p molten-reliability-model-core'`: 24 passed.
- `aremote 'cargo test -p molten --lib live_reliability::'`: 178 passed. One earlier run failed `service::harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` (a port claim outside this change); it passed on the rerun, alone and in the full filter.
- `aremote 'cargo test -p molten --lib fabric_consistency::chaoscontrol'`: 20 passed (callers of the unchanged default `canonical_value`).
- `aremote 'cargo test -p molten --bin molten importing::tests'`: 3 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean.
- `cairn validate --strict` and `cairn gate proposal|design|tasks align-live-evidence-import-bounds`: pass.

## Verification (2026-12-01, Aspen R4 integration)

On the integrated R4 tree (the five R4 changes merged on `9b6747e17`):

- `cargo fmt --all --check`: clean. Strict `cairn validate` and the proposal, design and tasks gates of every current change: pass.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `aremote 'cargo nextest run --profile ci'`: 2955 passed, 43 skipped, including `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops`, which flaked twice under `cargo test`.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`: 137 built, including `inherited-tracey-debt` and `live-reliability-profiles`. `cap-std-store-authority` rejected the ambient `std::fs` calls of the new chunk-store repair tests in `src/chunk/store/layout/tests.rs`. After they moved to `layout/tests/repair.rs` (`650bef04a`), `cap-std-store-authority`, `cap-std-test-workspaces` and `clippy` build, the 8 `blocks::layout` tests pass and Octet stays clean.
- Not run: a live import of the snapshot catch-up campaign; it reruns on the R4 cohort.
