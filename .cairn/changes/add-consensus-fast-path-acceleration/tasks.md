## Phase 1: Composite profile and contracts

- [x] [serial] [depends:model-consensus-fast-path-hazards] Define typed Nickel acceleration descriptors binding exact base algorithm/implementation identities, acceleration identity, compatibility cohort, conflict contract, quorum/recovery policy, topology, environment, resources, evidence refs, enablement posture, and non-claims. r[molten.consensus.fast_path_acceleration.profile]
- [x] [depends:fast-path-acceleration-profile] Implement pure descriptor compatibility and admission that checks base receive/propose/execute ordering prerequisites and denies unknown, disabled, stale, evidence-incomplete, wrong-base, wrong-membership, wrong-command-domain, live-incompatible, or silently defaulted profiles. r[molten.consensus.fast_path_acceleration.profile] r[molten.consensus.fast_path_acceleration.compatibility] r[molten.consensus.fast_path_acceleration.base_prerequisites]
- [x] [parallel] Add positive exact-composition fixtures and negative receive/propose reorder, proposal/execution reorder, wrong-base, stale-profile, missing-model, missing-live-engine, unsupported-capability, fallback-substitution, and claim-overreach fixtures. r[molten.consensus.fast_path_acceleration.compatibility] r[molten.consensus.fast_path_acceleration.base_prerequisites] r[molten.consensus.fast_path_acceleration.nonclaims]

## Phase 2: Extension conflict and normalized port boundaries

- [x] [serial] Add a versioned extension-owned pure conflict-classifier contract bound to application and command schemas, with conservative unknown handling and no engine/runtime handles. r[molten.consensus.fast_path_acceleration.conflict_binding]
- [x] [parallel] Keep extension outcomes normalized and engine-private while binding both paths to one canonical command/session/group/generation/epoch and policy/authority/resource cohort. r[molten.consensus.fast_path_acceleration.dual_path]
- [x] [parallel] Add positive independent-command and fallback fixtures plus negative false-non-conflict, schema drift, unresolved alias/range, identity mismatch, duplicate application, and engine-internal leakage fixtures. r[molten.consensus.fast_path_acceleration.conflict_binding] r[molten.consensus.fast_path_acceleration.dual_path]

## Phase 3: Live acceleration shell and recovery

- [x] [serial] [depends:fabric-consistency-service-runtime] Implement the supervised fast-path shell over admitted transport, durable state, time, membership, placement, fencing, resource, and base-engine ports without changing extension state semantics. r[molten.consensus.fast_path_acceleration.dual_path]
- [x] [depends:fast-path-acceleration-shell] Implement same-view superquorums, all-active-proposer promises, original-path fallback, independent acceleration views, recovery-set agreement, recovery/no-op markers, accepted-set carry-forward, and recovery-before-new-view admission. r[molten.consensus.fast_path_acceleration.recovery]
- [x] [parallel] Add static-membership three-replica and five-replica service profiles and explicit denial for dynamic membership, leadership transfer, Byzantine faults, interactive transactions, cross-group atomicity, and unsupported read/command classes. r[molten.consensus.fast_path_acceleration.compatibility] r[molten.consensus.fast_path_acceleration.nonclaims]

## Phase 4: Adaptive routing and evidence

- [x] [serial] Define typed Nickel routing profiles with named observation windows, attempt/probe bounds, resource thresholds, topology inputs, conflict observations, and backoff behavior; implement a pure decision core and thin telemetry shell. r[molten.consensus.fast_path_acceleration.adaptive_policy]
- [x] [parallel] Emit bounded profile/group admission, fast-commit range, fallback, recovery, view/epoch, aggregate health/resource, and benchmark evidence without per-message authority receipts. r[molten.consensus.fast_path_acceleration.evidence]
- [x] [parallel] Add operator status and dry-run enable/disable workflows that distinguish base-path health, fast-path health, three-node availability limits, current routing decision, recovery state, resource use, evidence refs, and non-claims. r[molten.consensus.fast_path_acceleration.evidence] r[molten.consensus.fast_path_acceleration.nonclaims]

## Phase 5: Simulation, live failure, and performance admission

- [x] [serial] [depends:fabric-whole-system-simulation] Run the same acceleration core through deterministic simulation for conflict, fallback, mixed-view, leader-failure-after-reply, stale-conflict, partition, quorum loss, crash/restart, interrupted recovery, cascading recovery, resource exhaustion, cancellation, and drain schedules. r[molten.consensus.fast_path_acceleration.production_admission]
- [x] [depends:fast-path-acceleration-recovery] Add distinct-process live tests for fast/original convergence, original-only equivalence, partitions, proposer crash, durable restart, recovery markers, stale-epoch fencing, and three-node/five-node availability. r[molten.consensus.fast_path_acceleration.production_admission] r[molten.consensus.fast_path_acceleration.validation]
- [ ] [depends:fast-path-acceleration-live-tests] Add environment-scoped benchmarks comparing base, acceleration-disabled, fixed-attempt diagnostic, and adaptive profiles across latency, throughput, tail latency, CPU, memory, network, contention, locality, and failure recovery; record accepted thresholds in typed policy rather than code. r[molten.consensus.fast_path_acceleration.production_admission]
- [ ] [depends:fast-path-acceleration-benchmarks] Add fail-closed production admission requiring the exact live base profile, model/simulation/live evidence, conflict-domain coverage, original-path non-regression, bounded recovery/resource impact, measured workload benefit, operator approval, and rollback posture. r[molten.consensus.fast_path_acceleration.production_admission]

## Phase 6: Validation

- [ ] [depends:fast-path-acceleration-production-admission] Run positive and negative descriptor, base-ordering prerequisite, conflict, port, identity, recovery, adaptive-policy, simulation, live-failure, benchmark, evidence, non-claim, rollback, and production-admission suites. r[molten.consensus.fast_path_acceleration.validation]
- [ ] [serial] [depends:fast-path-acceleration-validation] Run focused formatting/tests, Octet checks, Cairn validation and proposal/design/tasks gates, traceability coverage, live cluster evidence, and the smallest relevant Nix checks before sync and archive. r[molten.consensus.fast_path_acceleration.validation]

## Blocker

The [hazard model](../../archive/2026-08-24-model-consensus-fast-path-hazards),
[three-process base Raft validation](../../archive/2026-07-24-fabric-consistency-service-runtime/validation.md),
and [whole-system simulation](../../archive/2026-08-01-fabric-whole-system-simulation/evidence/validation.md)
are archived. The model and base simulation do not execute a live acceleration
path. The base Raft start planner still returns `production_admitted: false`.
This change remains blocked until an exact live base cohort has current
production-policy and operator admission. Do not substitute an in-process model,
fabricated quorum evidence, or external results for that cohort.

**Operator decision 1 (2026-11-29).** Implementation may proceed default-off and production-denied while this change stays open. The decision does not lift this blocker for sync, archive, live-engine selection, or any production claim:

- No artifact may claim production admission.
- Production acceleration still requires the base engine's production decision receipt from the change `admit-live-raft-production-cohort`. The fast-path kernel reads that receipt through the explicit input port `molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionPort`. The shell binds the port with `molten::fabric_consistency::fastpath::RegisteredBaseProduction`, which answers from `fabric_consistency::raft::production_admission_decision()`. That decision denies because no environment policy or operator approval exists, so the port returns `BaseProductionDenial::DecisionDenied`. `UnreceiptedBaseProduction` remains the pure binding with no decision source.
- Every live or production selection denies, and so does anything that depends on production admission. Even a matching receipt leaves production denied until task 16 exists.
- Still blocked on human inputs:
  - H1: the operator declares the environment and approves `live-raft-static-v1` for production;
  - H3: the operator accepts the benchmark thresholds and the rollout;
  - the RTT-bound environment needed for task 15's benefit claim.

## Verification (2026-11-29, tasks 1–6: descriptors, compatibility, conflict contract, dual-path identity)

**Scope.** Every item is pure and `no_std`, under `crates/molten-fastpath-core/src/acceleration/`:

- `blueprint` — the descriptor;
- `compose` — composite admission;
- `charter` — the conflict-classifier contract;
- `tether` — dual-path binding and normalized outcomes;
- `warrant` — the base production-admission port.

The Nickel side is `config/consensus-fastpath/acceleration-{contracts,profile}.ncl` plus `negative-acceleration.ncl`. `checks.consensus-fastpath-model-profile` exports the profile, asserts it is disabled and scoped to model or simulation, requires the control case to pass, and requires each of the 15 negative cases to fail.

**Non-claims.** Nothing here runs a live engine, sends fast-path traffic, or admits production. The checked-in descriptors are disabled. The experimental `Admitted` outcome is reachable only for pure-model and deterministic-simulation selections.

Tests by task:

- **Task 1:** the Nickel `control` case and the negatives. The negatives are production/live selection, wrong base, defaulted enablement, defaulted selection, dynamic membership, Byzantine faults, interactive transactions, range commands, claim overreach, a dropped non-claim, fallback substitution, a missing model, weakened recovery, and an unknown classifier. On the Rust side, `malformed_schema_policy_resources_and_contract_deny`.
- **Tasks 2–3:**
  - `tests::acceleration::compose`: exact three- and five-replica admission, base-only when absent, disabled fallback or denial, a silent default, unknown or stale generations, missing model, live-engine and fixture evidence, wrong base or version, live-incompatible, membership, command-domain and environment mismatches, receive/proposal/execution reordering, and three-replica fast-path loss.
  - `tests::acceleration::denials`: each unsupported capability, fallback substitution, claim overreach, live and production denial, the receipt being necessary but not sufficient, the unreceipted port, and the bounded Hegel property `hegel_live_and_production_selections_never_admit`.
- **Tasks 4 and 6:** `tests::acceleration::charter`: independent and conflicting point keys, independence still requiring a superquorum, schema drift, unresolved alias, range and unknown shapes, an invalid contract, an over-bound in-flight set, complete fixtures, and false-non-conflict / unsafe-independence findings.
- **Tasks 5 and 6:** `tests::acceleration::tether`: one canonical binding, each of the 11 identity-field mismatches (fencing epoch included), path role, at-most-once fast-then-original commit, transparent fast fallback, a conflicting session retry, and deliveries that do not reveal the path, proposer, or view.

Commands, all on leviathan except the local fmt and Cairn runs:

- `cargo test -p molten-fastpath-core` (via `aremote`): 59 passed, 0 failed (33 of them new).
- `cargo clippy --workspace --all-targets -- -D warnings` (via `aremote`): exit 0.
- `cargo octet check --artifact-dir target/octet` (via `aremote`): `Status: clean` across all workspace members.
- `MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check` (via `aremote`): passed. No manifest or lock changed.
- `anix build .#checks.x86_64-linux.consensus-fastpath-model-profile .#checks.x86_64-linux.molten-fastpath-core-no-std`: both built.
- `cargo fmt --all`, run locally: clean.
- `cairn validate --root . --policy …/cairn-policy.json --strict`, run locally: `valid: true`. The `cairn gate proposal|design|tasks add-consensus-fast-path-acceleration` gates are also valid.

## Verification (2026-11-29, slice B: routing policy, task 10 pure part)

Task 10 stays unchecked: its thin telemetry shell belongs to slice E (live shell). This slice adds the typed profiles and the pure decision core.

- **Nickel.** `config/consensus-fastpath/routing-{contracts,profile,negative}.ncl`. `original_only` (`original-only-routing-v1`, the only routing default, and the `routing_profile_ref` of both descriptors) and a disabled `adaptive_loopback` profile whose thresholds are unreviewed explicit inputs. `checks.consensus-fastpath-model-profile` requires both controls to pass and each of the 38 negative cases to fail, one per field.
- **Pure core.** `molten_fastpath_core::acceleration::helm` (Octet's path-segment rule rules out a module named `route`):
  - `course` holds `RoutingProfile` and `validate`;
  - `gauge` holds the bounded `TelemetryWindow`, which is fed caller ticks;
  - `helm::route(profile, window, PathAvailability) -> RouteDecision { choice, reason }`.
- **Tests.** `tests::acceleration::helm::{validation,verdicts,gates,ring,properties}`: 22 unit tests plus 2 bounded Hegel properties.
  - Each field has a negative case and a passing boundary.
  - The Hegel properties are `hegel_disabled_or_unavailable_never_routes_fast` and `hegel_missing_health_never_routes_fast`.

Commands:

- `cargo test -p molten-fastpath-core --lib` (via `aremote`): 88 passed, 0 failed (24 of them new).
- `cargo clippy -p molten-fastpath-core --all-targets -- -D warnings` (via `aremote`): exit 0.
- `cargo fmt --all -- --check` (via `aremote`): exit 0.
- `cargo octet check --artifact-dir target/octet` (via `aremote`): `Status: clean`, 0 findings.
- `anix build .#checks.x86_64-linux.consensus-fastpath-model-profile .#checks.x86_64-linux.molten-fastpath-core-no-std`: both built.

## Verification (2026-11-29, slices E and G1: live shell and deterministic simulation)

**Commits.** Both slices are merged onto code-freeze commit R `d10094c73`:

- merge `c61611d4e` brings slice E: `205a54de1` (test-fixture wiring and the release guard), `6c77f355c` (the shell, the fast-acceptance table, and the ALPN), and `b30ee4daa` (risk tests);
- merge `9754ba837` brings slice G1: `b3c653fe8`.

The merge regenerated `molten-core-no-std-build-plan.json` with the pinned unit2nix command. unit2nix reported every other plan already current for the merged manifests.

**Task 8 (checked).** This uses the mapping of the fast-path plan:

- the acceleration view is the Raft term, and the term's leader is the one active proposer;
- the leader's promise is that it feeds `Propose` in its acceptance order;
- fast positions count commands only, so election no-ops and markers take no position.

The pure parts are the `accept`, `muster` and `recover` kernels, `RecoveryGate` and `succession`. The shell parts are `shell/node/**`, which hold client work until the ordered recovery and its marker commit. Tests:

- `fastpath/tests/shell/risks/`:
  - `order`: a reversing or unordered buffer falls back, with a Hegel order property;
  - `views`: a wrong term or fencing epoch is dropped, and mixed-view acknowledgements fall back;
  - `recovery`: new work before the marker is rejected, and recovered commands dedupe or are proposed once;
  - `durable`: persist-before-acknowledge, with a Redb restart.
- The simulation's interrupted and cascading recovery schedules.

**Task 13 (checked).** `molten::fabric_simulation::fastpath` steps `molten-raft-core` through the shell's kernel binding, beside the same fast-path kernels, as a static three- or five-voter group.

- **Schedules.** There are scripted schedules for every listed class. Stale-conflict is the corpus scenario `stale-conflicting-predecessor`. Every `default_fault_corpus` scenario runs as a schedule.
- **Oracles.** After every choice the world checks `CommittedOrderAgreement`, `Recoverability`, at-most-once application, and no new-view command before the marker.
- **Planted defects.** Missing proposer acknowledgement, view-straddled acknowledgement, resume-before-marker, and acknowledge-before-persist are each caught by their scripted schedule.
- **Seeded runs.** 192 runs (66,360 choices) are all safe. Replay and shrinking are tested.

**Task 7 (left unchecked).** Implemented so far:

- `FastPathService` runs beside a real `ScopedLiveReplica`. It is a no-op for every decision except an admitted composite under the experimental loopback harness selection, which is compiled only under `test-fixtures` (operator decision D1).
- The shell has its own Iroh ALPN (`raft/iroh/fastpath.rs`), which reuses the authentication and budget machinery.
- The Redb fast-acceptance table (`raft/durability/acceptance.rs`) persists a record before it is acknowledged.
- On start, the shell checks membership, fencing and config epoch against the replica, and it enforces the resource envelope.

Still missing:

- **Supervision.** Nothing supervises or restarts the service; its caller drives `step`.
- **Time.** There is no time port. The shell reads no clock, and its aggregate windows take caller ticks.

**Task 11 (left unchecked).** The shell's bounded `FastPathLedger` holds at most 256 records, canonical Preserves hashed with BLAKE3. It emits admission, fast-commit range, fallback, recovery set and marker, view transition, and aggregate health. The offline verifier (`shell/reporting/verify.rs`) accepts a good run and rejects a tampered one. Still missing:

- No benchmark decision is emitted; that needs task 15.
- No shell path emits a rollback record.
- The aggregate windows carry zero latency samples.

**Non-claims.**

- No latency is measured, by the shell or by the simulation.
- No production admission. `checks.fastpath-loopback-release-guard` proves that `packages.molten` links a `molten-fastpath-core` without the harness selection.
- The simulation models the shell contract, not the live shell, transport, disk or clock.
- Random seeds catch only resume-before-marker: in 15 of 16 seeds on three replicas and 16 of 16 on five. The other three defects are caught only by their scripted schedules.

**Commands.** All run on the merged tree, on leviathan except where marked local:

- `cargo test -p molten --lib` with the filters `fabric_consistency::fastpath`, `fabric_consistency::raft::iroh` and `fabric_simulation::fastpath`: 106 passed (50, 21 and 35), 0 failed, 0 ignored.
- `cargo test -p molten-fastpath-core`: 142 passed. With `--features test-fixtures`: 144 passed.
- `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo clippy -p molten-fastpath-core --all-targets --features test-fixtures -- -D warnings`: both exit 0.
- `cargo fmt --all --check`: exit 0.
- `cargo octet check` with `-p` for all 21 workspace members and `--artifact-dir target/octet`: `Status: clean`, 0 findings.
- `scripts/no-std-kernel-plans.sh --check` and `scripts/git-source-hashes.sh --check`: both pass.
- `anix build` of `checks.x86_64-linux.{fastpath-loopback-release-guard,molten-core-no-std,inherited-tracey-debt}`: all three built.
- Local: `python3 scripts/ci-coverage.py ignored-tests` exits 0, and strict `cairn validate` reports `valid: true`.

## Verification (2026-11-30, wave 2: supervised shell, telemetry, rollback evidence and operator)

**Commits.** On top of `molten` `6168b9f41`:

- merge `1a9116f42` brings `4e3e49084` (supervision, the time port, telemetry, rollback evidence and the service profiles);
- merge `bd2db11ef` brings `a084ec7eb` (operator status and the enable and disable workflows);
- `d0a5041ee` wires the two seams between them. `fast_path_status` now reads the routing decision from the snapshot's `route` field rather than a caller argument. `FastPathSupervisor` implements `FastPathOperatorEffects`, so an operator disable rolls back through the supervisor that owns the service, and that service is never restarted. The snapshot has no `telemetry` field, so the operator tests' snapshot helper gains only a `route` default.
- `f76fb5d83` scopes the ambient-dependency guard in `checks.consensus-fastpath-model-profile`, which the merged shell failed. The guard forbade naming `std::time::Instant` anywhere under `src/fabric_consistency/fastpath`, but the shell's time port is an injected `fn() -> Instant`. The guard text is shared verbatim with the benchmark branch. Now:
  - `crates/molten-fastpath-core/src` keeps the full pattern: `flux_profiler`, `enable_profiler`, `std::fs`, `std::env` and `std::time::Instant`;
  - `src/fabric_consistency/fastpath` refuses `flux_profiler`, `enable_profiler`, `std::fs`, `std::env`, `Instant::now` and `SystemTime`, except under `tests/` and `bench/`. The shell may therefore name `Instant` only as the port's type, and production clock wiring stays outside `fastpath/`;
  - a planted-file negative fixture proves the shell guard catches `Instant::now` in a shell file and ignores it in a test-only module.

No manifest or lock changed.

**Task 7 (checked).** This closes the two gaps the slice E section listed:

- **Supervision.** `FastPathSupervisor` (`shell/supervision/`) owns the service and steps it through `tick`, which never fails and never blocks the base replica.
  - A failed step, including a fast-path transport receive error, falls back to the original path at once, and the pending fast-path answers become `Uncertain`.
  - After the typed `SupervisionPolicy` backoff, it restarts from the durable fast-acceptance table. Too many failures within the restart window leave the service original-only.
  - Drain, stop and rollback are graceful.
- **Time.** `FastPathPorts` carries an injected monotonic clock, capped at a 100-year horizon, and a sample interval. Windows, latency, backoff and drain deadlines all read that clock; the core reads none.

Transport (the Iroh ALPN), the durable Redb table, and the membership, placement, fencing, resource and base-replica bindings were already in place from slice E. `molten-raft-core` transitions are unchanged.

Tests are in `fastpath/tests/shell/supervised/{restart,drain,mesh}` and `tests/shell/caps`.

**Task 9 (checked).** `fastpath/tests/shell/supervised/profiles` covers the service profiles:

- the three- and five-replica profiles each start beside a live Raft group of their own voter count, and the five-replica profile runs live;
- a profile beside the other voter count is denied;
- on both profiles, each unsupported capability is denied at start: dynamic membership, leadership transfer, Byzantine faults, interactive transactions, cross-group atomicity, and unsupported command and read classes;
- a profile that leaves a denial undeclared is denied;
- a denied service opens no table, sends no frame, records its denial, and serves the original path.

**Task 10 (checked).** Slice B supplied the typed Nickel routing profiles and the pure `helm` core. The thin telemetry shell (`shell/telemetry/`) now measures fast and base latency, conflicts, fallbacks, health and resource use in bounded rings, and feeds them to `HelmRouter` at ticks of the time port. The status snapshot reports the last route decision.

Tests are in `fastpath/tests/shell/supervised/gauges` and in `rollback`'s helm-routed leader test. Missing or stale telemetry routes original-only or denies, saturation backs off, and fresh measured telemetry lets one bounded probe through.

**Task 11 (left unchecked).** Everything except benchmark evidence is now emitted:

- aggregate windows carry measured fast and base latency;
- `disable(&RollbackEvidence)` appends a rollback record, and the offline verifier re-checks it;
- a forged rollback is rejected as `RollbackEnables`, and a flipped byte as `RecordRefMismatch`.

The task's text also names benchmark evidence. That belongs to task 15, which is still open, and it is the only reason task 11 stays open.

**Task 12 (checked).** `operator/fastpath.rs` maps the shell's `FastPathStatusSnapshot` to `FastPathStatus`, and it is the only place that does. The status reports:

- base and fast health, and `path_availability`;
- the three-replica limit;
- the routing decision, taken from the snapshot;
- the recovery phase and resource use;
- the evidence ref and record count, and the non-claims;
- `production_admitted: false`, bound to the live Raft denial receipt through `is_production_denial`.

The status is refused if it is bound to another receipt, claims production, drops a required non-claim, or reports a route while inactive.

`Action::{EnableAcceleration, DisableAcceleration}` follow the preflight pattern:

- Enable never applies. Live and production selections always deny. It reaches `DryRun` only for an admitted, active loopback-harness service.
- Disable, the rollback, is never denied.

Tests are in `operator/fastpath/tests{,/actions}`, plus `an_operator_disable_through_the_supervisor_appends_a_verified_rollback`. That test executes an operator disable through the supervisor and checks three things: the supervisor reaches `RolledBack`, the appended record is the planned rollback with the execution's effect ref, and the offline verifier accepts the run.

**Non-claims.**

- **No production admission.** Every live and production selection still denies, and `production_admitted` stays false and bound to the denial receipt. The experimental loopback selection is compiled only under `test-fixtures`.
- **No benefit claim.** The measured latency samples come from loopback tests on a scripted clock and support no performance claim.
- **Benchmarks deferred.** Benchmark records and thresholds are deferred to task 15.
- **Blockers unchanged.** H1 and H3 still block production admission, any benefit claim, sync and archive.

**Commands.** All run on leviathan except where marked local. The cargo runs below used `d0a5041ee`; `f76fb5d83` changes only the flake guard and one doc comment.

- `cargo test -p molten --lib` with these filters, 0 failed and 0 ignored in each:
  - `fabric_consistency::fastpath`: 89 passed;
  - `fabric_consistency::operator`: 12 passed;
  - `fabric_consistency::raft::iroh`: 21 passed;
  - `fabric_simulation::fastpath`: 35 passed.
- `cargo test -p molten-fastpath-core`: 142 passed. With `--features test-fixtures`: 144 passed.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo clippy -p molten-fastpath-core --all-targets --features test-fixtures -- -D warnings`: both exit 0.
- `cargo octet check` with `-p` for all 21 workspace members and `--artifact-dir target/octet`: `Status: clean`, 0 findings.
- Local: `cargo fmt --all --check` exits 0, `python3 scripts/ci-coverage.py ignored-tests` exits 0, and strict `cairn validate` reports `valid: true`.
- `anix build -L --rebuild .#checks.x86_64-linux.fastpath-loopback-release-guard`: exit 0.
- `anix flake check -L --keep-going` on `f76fb5d83`, with this section in the tree: exit 0. Its `molten` nextest ran 4,860 tests, all passed, with 43 skipped.
  - An earlier rail on `d0a5041ee` failed in two places:
    - the ambient-dependency guard, which `f76fb5d83` fixes;
    - one run of `live_reliability::publicfixtures::lost_acknowledged_writes_remain_acknowledged_before_empty_public_reads`, which completed `Info` instead of `Ok`. That test is untouched by this merge, and it then passed 30 of 30 isolated runs.
  - No `hegel_chunk_store_determinism` timeout occurred.

## Verification (2026-11-30, slices G2 and H: live tests, benchmarks, aggregate suite)

**Commits.** `b0de6346e` (distinct-process live tests) and `ea37ff8fb` (benchmarks, verdict input, aggregate suite), merged onto `575fb5fce`. The only conflict was the benchmark block in `flake.nix`, which this side lacked; both sides already carried the same ambient-dependency guard.

**Task 14 (checked).** `fabric_consistency::raft::live_process::fastpath`, compiled only with the D1 loopback selection: 12 tests across three- and five-process loopback clusters. Each child is a `ScopedLiveReplica` over its own Redb root with `FastPathSupervisor`, the fast-path ALPN and its own fast-acceptance table, and the parent drives children through numbered command files with bounded, fail-closed waits on published canonical state.

- Convergence, with a forged non-leader `Accept` and a swapped `Accept` pair refused.
- Disabled-descriptor equivalence: base evidence and health hashes, log and answers equal an unshelled base run, with zero fast frames and no table.
- Partition and heal; proposer crash with marker gating; durable restart with the tables kept (the commit survives) and with the followers' tables deleted (it is lost everywhere).
- Stale-term, stale-epoch, foreign-group and non-leader frames refused.
- Availability: with three nodes and one down there is no fast commit while the base keeps committing; with five nodes the fast path survives one loss and not two.
- leviathan: three sequential runs 12/12 and one run beside the existing `live_process` suite 24/24, with no flakes.

**Task 11 (checked).** The bounded ledger now also carries canonical benchmark records. The ledger and the offline verifier refuse a benchmark record that claims a benefit or non-regression, names an accepted threshold, or binds an environment, alongside the admission, fast-commit, fallback, recovery, view, aggregate and rollback records already listed above.

**Task 15 (open).** Typed profiles `config/consensus-fastpath/benchmark-{contracts,profile,negative}.ncl` (40 negative cases in `checks.consensus-fastpath-model-profile`) and a harness at `raft::live_process::fastpath::bench` run the base, acceleration-disabled, fixed-attempt and adaptive arms on the loopback cluster and record latency p50/p99/max, throughput, CPU, peak memory, loopback network bytes, contention and partition-recovery time. Every record is loopback, environment-unbound and non-claim, with thresholds `unaccepted` and an inconclusive verdict. The smoke run is sized to the live node's 128-record uncompacted log; a longer run needs log compaction first. The benefit claim needs the RTT-bound environment (H1) and threshold acceptance needs the operator (H3).

**Task 16 (open).** `verdict::benchmark_input` feeds the benchmark record into the production verdict. Unaccepted thresholds, a loopback benchmark, a missing operator approval (H3) and a missing base production receipt (H1) each deny with their own reason; only the synthetic pure-test cohort admits. Positive admission needs H1 and H3.

**Task 17 (open).** The nextest profile `fastpath`, run with `--workspace`, aggregates every positive and negative fast-path suite (304 passed); `checks.nextest-config` reads it back. Its production-admission suite covers denial only until task 16 can admit.

**Task 18 (open).** The gates below pass; sync and archive stay blocked on H1 and H3.

**Non-claims.** Loopback distinct-process evidence is not cross-host or production evidence. Benchmark numbers are diagnostic only: no benefit, no accepted threshold, no production admission.

**Traceability.** The live and benchmark suites are D1-gated: `raft::live_process::fastpath` is declared inside `with_loopback_harness!`, and the inherited-debt guard does not follow a module declared inside a macro invocation, so markers there count as uncompiled (the first rail on the merge reported nine such files). Their `r[verify ...]` markers were removed rather than raising the guard's zero baseline; the compiled shell and core tests keep the requirements' markers. Accepted-requirement counts are unchanged (3,248 requirements, 1,274 referenced, 779 covered, 2,469 uncovered).

**Commands on the merged tree** (leviathan unless marked):

- `cargo nextest run --workspace --profile fastpath`: 304 passed, two slow (the five-process availability test at 70 s and the proposer-crash test at 66 s).
- `anix flake check -L --keep-going`: every check passed except `inherited-tracey-debt`, which reported the nine uncompiled marker files above; its `molten` nextest ran 4,887 tests, all passed, 43 skipped. After the marker removal, `anix build .#checks.x86_64-linux.inherited-tracey-debt` passes with `uncompiled_marker_files=0`.
- Local: `cargo fmt --all --check` exits 0.
