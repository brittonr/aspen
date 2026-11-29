# Tasks

- [x] [serial] Update `.config/nextest.toml` so `profile.ci` and `profile.deterministic` include `molten-core`, `molten-node-host`, and `molten-release-policy` alongside `molten`. r[molten.testing.ci_workspace_member_coverage]
- [x] [serial] Wire `crates/molten-core` and `crates/molten-release-policy` unit tests into `flake.nix` (`checks.nextest` and member check outputs) and verify failure propagation on a deliberate negative regression. r[molten.testing.ci_workspace_member_coverage]
- [x] [serial] Expand `[workspace.metadata.octet]` in `Cargo.toml` to include `molten-core` and `molten-release-policy`, wire hermetic workspace Octet into `flake.nix`, and resolve orphaned `checks/content-replication-octet` and `checks/dag-sync-octet` directories. r[molten.evidence_gates.ci_octet_and_cairn_hermetic]
  - Open until 2026-11-28 (resolved by the CoreOctetMerge note below): expanding `default_scope` makes plain `cargo octet check` `warning-only` (3,492 findings in the four-member run, all in `molten_core` and `molten-release-policy`; `molten`/`molten-node-host` 0), which the strict source gate and the startup binding deny. Per parent decision, `default_scope` stays `molten` + `molten-node-host` until a debt burndown empties the baseline. Done and verified: the orphaned `checks/content-replication-octet` and `checks/dag-sync-octet` are retired (never wired; workspace Octet covers their `molten-core` modules). `checks.octet-workspace` compares individual finding identities (crate, file, lint, and an anchor hashing the finding's whitespace-normalized line with its two nearest non-blank lines above and below, plus the ordinal of that window among identical windows in the file) against `config/testing/octet-workspace-baseline.json` (schema v3: 1,942 identity rows, total 3,492, regenerated with the documented `nix build .#octet-workspace-findings` + `scripts/ci-coverage.py octet-baseline write` command). Every file this change touched contributes 0 findings. The planted `molten-core` violation is reported as `octet-new-finding:molten_core:crates/molten-core/src/codec.rs:no_unwrap:sha256:f1086c9973af2e95#1:0->2`, with no other diagnostic.
  - Progress (2026-11-26, PolicyOctet): `molten-release-policy` is at zero Octet findings (`cargo octet check -p molten-release-policy` reports `clean`; its 105 baseline findings are gone from `config/testing/octet-workspace-baseline.json`), with no behavior change: qualified owner paths replace non-trait and renamed imports, `profile.rs` became `declared.rs`, the `observe` functions dropped the repeated `observe` prefix, the `observe` tests moved to `observe/tests.rs`, the archive bool reads `is_archive_present`, unprofiled git dependencies collect into a `BTreeSet`, and `main` hands `std::env::args_os` to `run` as its argument source instead of calling it. `molten-core` remains, so `default_scope` still waits on its burndown.
  - Done (2026-11-28, CoreOctetMerge): eleven burndown slices took `molten-core` from 3,398 findings to 0 with no behavior change, so `default_scope` now lists every workspace member (`molten-core` and `molten-release-policy` joined) and the reviewed-debt baseline is gone. `config/testing/octet-workspace-baseline.json`, the anchor/identity code and the `octet-workspace-findings` package are removed; `scripts/ci-coverage.py octet-clean` denies any finding in any member, a member missing from the run or from `default_scope`, a failed cargo process, or an incomplete index, and `checks.octet-workspace` requires the planted `molten-core` violation to be the planted run's only distinct diagnostic, at its exact line. See the verification section below.
- [x] [serial] Wire hermetic pinned `cairn validate --strict` into `flake.nix` and align `.pre-commit-config.yaml` to avoid unpinned `../cairn` drift. r[molten.evidence_gates.ci_octet_and_cairn_hermetic]
- [x] [parallel] Add CI feature-matrix compilation and unit test checks for self-contained optional Cargo features and audit/classify all 49 `#[ignore]` tests. r[molten.testing.feature_and_ignore_ci_accounting]
  - `checks.feature-matrix` (`nix/feature-matrix.nix`) is green:
    - All 14 optional features pass `cargo check --all-targets` in isolation over the vendored lock.
    - Per test target (library, binaries, integration tests), the union build runs every test that does not exist under default features (`scripts/ci-coverage.py feature-tests`); each feature-gated target must execute at least one test. Integration targets gated by `required-features` or a crate-level `#![cfg(feature = ...)]` come from `cargo metadata`; the only reviewed exception (`config/testing/feature-gated-targets.toml`) is `test:doltlite_oracle`, whose sole test is ignored and runs on its rail.
    - The DoltLite oracle test passes against the Nix-built cohort, and the rail's ignored-test evidence check passes.
    - Making it green needed two environment fixes: carrying choregraph's repository-root sources for crane vendoring, and a pinned CA bundle (`SSL_CERT_FILE`) for reqwest's rustls verifier.
  - The 49 ignored tests are classified in `config/testing/ignored-tests.toml` and enforced by `checks.ci-coverage-audit`. A railed entry must be selected by the named rail's own definition (its flake binding and the Nix files it imports, or a workflow `cargo test ... --ignored` command), and each Nix rail (`feature-matrix`, `job-captured-nickel`, `tpm2-sealed-identity`) runs `ci-coverage.py ignored-rail-evidence` on its libtest output. The new `checks.job-captured-nickel` rail runs the four captured-Nickel tests (4 passed).
- [x] [parallel] Add `hegeltest` to `crates/molten-core` and author deterministic `#[hegel::test]` properties for core identity, merge, reservation, and Prolly invariants. r[molten.testing.molten_core_hegel_properties]
- [x] [serial] Update `AGENTS.md` and `docs/distributed-testing.md` to document exact CI workspace scope and run strict Cairn validation plus Nix check verification. r[molten.testing.ci_workspace_member_coverage] r[molten.evidence_gates.ci_octet_and_cairn_hermetic]
  - Docs updated: `AGENTS.md`, `docs/distributed-testing.md#ci-workspace-scope` (which carries the baseline regeneration command), and `docs/development.md`. Strict Cairn validation and every new or changed Nix check pass; see Verification.

## Verification (2026-11-26, CiCoverage: all 7 tasks)

- `aremote 'cargo test -p molten-core --test hegel_properties'`: 12 passed (identity ×3, merge ×3, lease ×2, reservation ×1, Prolly ×3). The first run surfaced real shrunk counterexamples (test-oracle bugs, fixed).
- `aremote 'cargo test -p molten-node-host -p molten-release-policy'`: node-host 6 + 5 (`nodehostboundary`, fixtures now `include_str!`), release-policy 7 passed. `aremote 'cargo clippy -p molten-node-host -p molten-core -p molten-release-policy --all-targets -- -D warnings'`: clean.
- Negative regression (temporary, reverted, `cmp`-verified against originals):
  - `world_merge::select_key` returned `left` for a left-unchanged key. `anix build .#checks.x86_64-linux.molten-core` failed: 805 tests, 4 failed, including `keyed_values_merge_disjoint_changes_and_preserve_concurrent_conflicts`.
  - `parse_git_source` swapped its tuple. `anix build .#checks.x86_64-linux.molten-release-policy` failed: 7 run, 1 failed (`git_source_parser_accepts_exact_https_source`).
- Positive `anix build` exit 0: `checks.molten-core` (includes `hegel-coverage --junit`), `checks.molten-node-host`, `checks.molten-release-policy`, `checks.nextest-config` (planted drop of `molten-core` denies), `checks.cairn-validate-strict` (planted malformed change denies), and `checks.ci-coverage-audit` (`scripts/test_ci_coverage.py`: 17 passed, plus the ignored-test, Hegel, and nextest-scope audits).
- `cairn validate --strict` with the pinned policy: valid. `nix flake lock` only added the `cairn-validator` input; no existing locked input changed.
- `anix build .#checks.x86_64-linux.job-captured-nickel`: 4 passed.
- Vendoring fixes:
  - The first `octet-workspace`/`feature-matrix` attempts failed on a mantle vendoring FOD; the parent copied the FOD output to leviathan.
  - `feature-matrix` then failed on choregraph crates' repository-root mounts (`#[path = "../../../vendor/kamacite-core-selected/..."]`, `include_bytes!("../../../../../library/...")`), which crane vendoring drops. Fixed in `nix/startup-octet-cohort.nix` by carrying `vendor/`, `library/`, and `contracts/` beside each referencing crate and rebasing the relative paths by file depth.
  - 24 `content-store-object-storage` tests then failed with `s3 client: builder error` (no trust store in the sandbox). Fixed with `SSL_CERT_FILE`.
- Final green runs: `anix build .#checks.x86_64-linux.feature-matrix` (exit 0); `anix build` of `checks.octet-workspace`, `checks.molten-core` (805 passed), and `checks.ci-coverage-audit` (exit 0); `anix build` of `checks.nextest` (3,322 run, 3,322 passed, 40 skipped), `checks.cairn-validate-strict`, and `checks.nextest-config` (exit 0).
- Octet cleanliness of touched files: `aremote 'cargo octet check -p molten-core'` shows 0 findings in the `hegel_properties` test target (was 89). The pinned-zero `molten`/`molten-node-host` stay at 0 in `checks.octet-workspace`.
- First full `anix build .#checks.x86_64-linux.nextest`: 3,322 tests, 3,320 passed, 2 failed, both with Hegel `FailedHealthCheck: TooSlow` (fewer than 10 valid cases in 30 s).
- Hegel TooSlow triage:
  - Pre-existing: on the unmodified main checkout, `aremote 'cargo test -p molten --lib <path> -- --exact'` failed both the same way (chunk: 2 valid in 38.7 s; rewrite: 4 valid in 35.9 s). The parent separately reports `workload::…hegel_blob_ref_submission…` at 143 s isolated.
  - Root cause: fixed per-case durable-storage I/O whose cost depends on builder load. Bounding the chunk input to 8 chunks left it at 3 valid in 30.2 s, so that change was reverted.
  - Fix: every I/O-bound root property now runs a small explicit derandomized, database-free `test_cases` bound with `suppress_health_check = [hegel::HealthCheck::TooSlow]`, recorded in a comment on each test:
    - chunk 32→2
    - rewrite 12→3
    - workload 4→2
    - artifact closure 16→6
    - catalog 12→6
    - typed storage 16→8
    - eval cache 16→8
    - MCP 10→8
  - Before, all under `--test-threads 4`: chunk failed or 159 s; rewrite failed or 37 s; workload 143 s isolated; artifact 33 s; catalog 24 s; cells 20 s; memo 20 s; MCP 12.5 s. A heavier-load run with only test counts reduced still failed 5 TooSlow checks.
  - After, `aremote 'cargo test -p molten --lib hegel_'` (4 threads, concurrent feature-matrix build): all pass; worst chunk 51 s, cells 48 s, catalog 44 s, MCP 29 s, others ≤18 s. `cargo clippy -p molten --all-targets -- -D warnings`: clean.
- `Cargo.lock` gained `hegeltest` under `molten-core`. `build-plan.json` and `release-policy-build-plan.json` were regenerated with the pinned `unit2nix` at the original plan path: new `cargoLockHash`/`inputsHash` and `molten-core` devDependencies only.

## Verification (2026-11-26, CiCoverageFix: review findings)

- `python3 scripts/test_ci_coverage.py`: 37 passed (locally and inside `checks.octet-workspace`/`checks.ci-coverage-audit`). New negative cases, each failing on the pre-fix logic:
  - a member whose JUnit cases are all `<skipped>`;
  - a swapped Octet finding: finding A repaired and the same lint on an identical line in another function of the same file, counts and line text unchanged. With the earlier line-only anchor this test fails (the check passes). A second case swaps between fully identical windows, which only the ordinal separates;
  - baseline duplicate rows, a wrong `total`, and the v1 schema;
  - an ignored-test selector left only in another rail or an unused constant, a rail without an evidence check, and a workflow that only `echo`es the selector;
  - rail logs where the test did not pass;
  - a failing feature-gated integration assertion, a gated target that executes nothing, an unbuilt gated target, and stale classifications.
- `anix build -L` exit 0: `checks.x86_64-linux.feature-matrix`, `octet-workspace`, `ci-coverage-audit`, `nextest-config`, `job-captured-nickel` (4 passed, evidence check passes), `tpm2-sealed-identity` (1 passed, evidence check passes), and `nextest` (3,322 run, 3,322 passed, 40 skipped).
- `checks.feature-matrix` per-target summary:
  - `lib:molten`: 141 gated, 133 passed, 8 ignored.
  - `test:componentrpc`: 5 passed. `test:executable_extent`: 6 passed. `test:job_dag_construction`: 17 passed.
  - `test:doltlite_oracle`: 1 ignored (classified `ignored-inventory`); its DoltLite rail run passed.
  - No binary target has feature-gated tests.
  - Planted fault (temporary, reverted, `git diff` clean): `tests/componentrpc.rs:9` expected a wrong string. `anix build -L .#checks.x86_64-linux.feature-matrix` then failed: `componentrpc` reported 4 passed and 1 failed, and the check printed `feature-gated-tests-failed:test:componentrpc`. Before this change the matrix never ran that target.
- Octet baseline: regenerated from `nix build .#octet-workspace-findings` with `scripts/ci-coverage.py octet-baseline write` (schema v3, 1,942 identity rows, total 3,492; the earlier line-only v2 anchor merged 12 more rows).
  - The planted `molten-core` violation reports only `octet-new-finding:molten_core:crates/molten-core/src/codec.rs:no_unwrap:sha256:f1086c9973af2e95#1:0->2`.
  - Real-data swap: one `no_unwrap` index row in `crates/molten-core/src/compute_capacity/mod.rs` was moved from line 607 to 608. The file count stays 2, but the check reports one `octet-new-finding` and one `octet-baseline-stale`, exit 1.
- Ignored-test binding on real data:
  - Re-railing the tpm2 entry to `nix:job-captured-nickel` denies with `ignored-test-rail-does-not-select`. The selector text still exists in `nix/tpm2-identity.nix`.
  - The real `job-captured-nickel` `run.txt` passes `ignored-rail-evidence`. With one test's line removed, it denies with `ignored-rail-test-not-passed`.
- Hegel inline tokens: `aremote 'cargo test -p molten --lib -- hegel_blob_ref_submission_rejects_inline_tokens_and_records_pin_lifecycle hegel_chunk_store_determinism_range_resumable_and_no_dangling'`: 2 passed (chunk 191 s under a concurrent Octet build).
  - The planted fault dropped `inline-dataset` from `reject_blob_ref_job_inline_tokens`, and the property FAILED. The value was still rejected for another reason, so the old `is_err()` check would have passed; the new `found inline token {token}` message assertion (body.rs:127) caught it. The fault was reverted.
- Hegel review of the other seven reduced properties (artifact closure, catalog, MCP, eval cache, rewrite, typed storage, chunk store): the first six draw only a salt and check every claimed branch in every case.
  - The chunk-store property could draw a single-chunk or empty object in both of its 2 cases. Each case now stores at least two chunks and also reads the range that spans the first chunk boundary.
  - The property moved from `src/chunk/parts/store/tests/m000/p000/body.rs` (299 lines) to `p005`.
- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean. The Octet findings run has 0 findings in `molten`, which includes every touched Rust file. `cargo fmt --all`: no changes.
- `cairn validate --strict` with the pinned policy: valid.

## Verification (2026-11-26, CiCoverage: merge of `cairn/swarm-core-no-std-20261126` at `054b09732`)

- Conflicts resolved:
  - `.config/nextest.toml`: `ci`/`deterministic` select all 11 workspace members, including the 7 no_std kernels; the integration `default` override and the `no-std-kernels` profile are kept.
  - `AGENTS.md`, `flake.nix`: every integration kernel/no_std check is kept alongside every rail added here. The kernel crates join `workspaceTestBinarySets`, so the hermetic `checks.nextest` runs them like molten-core.
  - The deleted chunk shards' bounded Hegel property, with its multi-chunk and boundary-range edits, moved to `src/chunk/store/tests/basics.rs`.
- `crates/molten-core/Cargo.toml`: `[[test]] hegel_properties` with `required-features = ["std"]`, so the no_std profile (`molten-core-no-std`) does not build the std-only Hegel suite.
- Plans regenerated with `--force` (at the integration plan path; `cargo metadata --locked` OK; `scripts/no-std-kernel-plans.sh --check` OK):
  - `build-plan.json`
  - `release-policy-build-plan.json`
  - `molten-core-no-std-build-plan.json`, with `--no-default-features --features executable-extents` as `checks.molten-core-no-std` requires
  - `nix/no-std-kernels/*`
- Octet:
  - The workspace run takes `-p` for every member, read from the manifests.
  - Pinned-zero crates are now derived from `[workspace.metadata.octet] default_scope` (molten, molten-node-host, kernels) instead of a fixed list.
  - The baseline was regenerated from the merged findings: 3,504 findings, 1,950 rows (`molten_core` 3,398, `molten-release-policy` 105, `fastpathquint` 1).
  - The planted molten-core violation still reports `octet-new-finding:...codec.rs:no_unwrap:...:0->2`.
- New `#[ignore]` (`src/preserves/bridge/tests/throughput.rs::writer_tree_and_borrowed_paths`) inventoried as `diagnostic-only`/`reviewed-exclusion`.
- leviathan:
  - `cargo check --workspace --all-targets` and `cargo clippy --workspace --all-targets -- -D warnings`: clean.
  - `cargo nextest run --workspace --profile ci`: 3,698 run, 3,698 passed, 41 skipped.
  - `python3 scripts/test_ci_coverage.py`: 37 OK.
  - Strict `cairn validate`: valid.
- `anix build --keep-going` exit 0:
  - `octet-workspace`, `cairn-validate-strict`, `molten-core-no-std`, `molten-preserves-core-no-std`, `license-boundary`
  - `ci-coverage-audit`, `nextest-config`, `molten-core` (846 passed), `job-captured-nickel` (4 passed)
  - `feature-matrix`: union lib 137 passed / 8 ignored, gated targets green, DoltLite passed
- `checks.nextest`: 3,698 run, 3,686 passed, 12 failed. All 12 spawn children through `/proc/<pid>/fd/<n>` under the sandbox's multi-call busybox `/bin/sh`; they are owned by `cairn/swarm-live-adapter-sandbox-20261126`:
  - `fabric_execution::tests::live::{adapter_clears_environment_round_trips_input_and_publishes_bounded_output, adapter_bounds_output_and_preserves_publication_failure_receipt, adapter_preserves_rejected_exit_and_descendant_teardown, adapter_reports_timeout_cancellation_and_definite_spawn_failure}`
  - `fabric_execution::tests::binding::{live_adapter_denies_stdin_bytes_that_do_not_hash_to_the_admitted_reference, live_adapter_refuses_terminal_retries_but_retries_definite_prestart_failures, live_adapter_remeasures_an_executable_changed_after_a_cached_measurement}`
  - `fabric_execution::tests::simulation::live_and_compositions_share_command_and_outcome_shape`
  - `capability_qualification::products::effect::tests::no_started_child_or_untyped_failure_is_not_uncertain_effect_evidence`
  - `capability_qualification::tests::producers::{host_work_stays_unknown_after_a_started_process_effect, started_child_effect_without_completion_stays_unknown, uncertain_host_work_is_never_readmitted_or_repeated}`

## Verification (2026-11-26, PolicyOctet: `molten-release-policy` Octet burndown)

- `cargo octet check -p molten-release-policy --artifact-dir target/octet-policy`: before `warning-only`, 105 findings; after `clean`, 0 findings.
- `cargo test -p molten-release-policy`: 7 passed before and after (all in the `src/main.rs` unit-test binary).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo fmt --all --check`: clean.
- Baseline rewritten with `nix build .#octet-workspace-findings` and `scripts/ci-coverage.py octet-baseline write` (scope: the 11 workspace members; the leviathan copy's materialized `vendor/vm-cohort` path member is excluded, as in `workspacePackageNames`): total 3,504 → 3,398, all `molten_core`. The run also dropped a stale `fastpathquint` `no_unwrap` row; `tests/fastpathquint.rs` no longer calls `unwrap()`.
- `nix build .#checks.x86_64-linux.octet-workspace`: pass (37 tests OK). `nix build .#checks.x86_64-linux.release-dependency-profile`: pass (`decision=pass rows=35 archives=4`). The `--help`, unknown-argument, malformed `--evidence-source` and missing-value error texts are unchanged.

## Verification (2026-11-28, CoreOctetMerge: task 3)

- Findings per slice (each a branch on integration `6c0716b44`, merged in this order; counts from each slice's own before/after Octet run):
  - simulation (`fabric_simulation`, `world_faults`, `addressable_actor`, `committed_stream`): 264 → 0 (`molten-core` 3,398 → 3,134);
  - release (`release_dependency`): 312 → 0;
  - durability (`protocol_oracle`, `fabric_durability`, `consensus_recovery`): 300 → 0;
  - observability (`fabric_observability`, `compute_capacity`): 245 → 0;
  - extension (`system_extension`): 454 → 0;
  - binding (`live_binding`, `startup_binding`, `outside_in`, `federation`, `cluster`): 276 → 0;
  - time (`fabric_time`): 365 → 0;
  - identity (`fabric_crypto_identity`, `fabric_membership`): 277 → 0;
  - transport (`fabric_transport`): 333 → 0;
  - stores (`collaboration_scope`, `content_store_adapter`, `marble_store`, `world_witness`): 302 → 0;
  - fabric (`codec`, `fabric`, `stack`): 270 → 0.
  - The eleven sum to the baseline's 3,398. Merge conflicts were confined to the `crates/molten-core/src/lib.rs` mount and facade blocks (every block kept, ordered by public name), the `flake.nix` traceability greps (the stack split's paths beside the protocol kernel's) and one doc link pair (`fabric/privilege.rs`, `system_extension/manifest/intake.rs`).
- Scope change: `default_scope` gains `"-p", "molten-core",` and `"-p", "molten-release-policy",`; with the 13 existing entries it names all 15 members. The unit2nix plans were regenerated for the new root manifest (input hashes only).
- `aremote 'cargo check --workspace --all-targets'` after the third, sixth, ninth and eleventh merge: pass each time.
- `aremote 'cargo octet check -p molten-core -p molten-release-policy --artifact-dir /tmp/octet-coremerge-pre'` after the merges: `Status: clean`, 0 findings for each.
- `aremote 'cargo octet check --artifact-dir /tmp/octet-coremerge'` (default scope, every member): `Status: clean`, 0 findings. The pre-commit `cargo octet check` hook passed on every commit.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `cargo fmt --all --check` (local): clean.
- `aremote 'cargo test -p molten-core -p molten-release-policy -p molten-raft-core -p molten-node-host -p molten-capability-authority-core'`: every binary passed (`molten-core` lib 853, `hegel_properties` 12; no failures).
- `aremote 'cargo test -p molten --test cliharness octet'`: 4 passed (the `cli_octet_*` fixtures read `default_scope` from the manifest).
- `aremote 'cargo nextest run --workspace --profile ci'`: 3,941 run, 3,941 passed (1 slow), 41 skipped; none of the four load-sensitive tests timed out, so no isolated rerun was needed.
- `python3 scripts/test_ci_coverage.py` (local): 39 passed, including the new `octet-clean` negatives (finding in any member, narrowed run, member outside `default_scope`, failed cargo, incomplete index, unparsed index line) and the planted-violation case. `aremote 'MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check'`: pass.
- `AREMOTE_TIMEOUT=14000 anix build --keep-going --no-link -L` of `checks.x86_64-linux.{octet-workspace, ci-coverage-audit, nextest-config, molten-core, molten-core-no-std, molten-release-policy, cairn-validate-strict}` and all 19 `*-octet-deny-all` checks: exit 0 (`molten-core` nextest 865 passed, `molten-release-policy` 7 passed). The first attempt failed `octet-workspace`, because Octet reports the planted line once per target, and `molten-core-no-std`, on the stale plan fingerprint; both were fixed before the passing run.
- `cairn validate --strict` with the pinned policy before archiving: valid.
