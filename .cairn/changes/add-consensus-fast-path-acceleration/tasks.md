## Phase 1: Composite profile and contracts

- [x] [serial] [depends:model-consensus-fast-path-hazards] Define typed Nickel acceleration descriptors binding exact base algorithm/implementation identities, acceleration identity, compatibility cohort, conflict contract, quorum/recovery policy, topology, environment, resources, evidence refs, enablement posture, and non-claims. r[molten.consensus.fast_path_acceleration.profile]
- [x] [depends:fast-path-acceleration-profile] Implement pure descriptor compatibility and admission that checks base receive/propose/execute ordering prerequisites and denies unknown, disabled, stale, evidence-incomplete, wrong-base, wrong-membership, wrong-command-domain, live-incompatible, or silently defaulted profiles. r[molten.consensus.fast_path_acceleration.profile] r[molten.consensus.fast_path_acceleration.compatibility] r[molten.consensus.fast_path_acceleration.base_prerequisites]
- [x] [parallel] Add positive exact-composition fixtures and negative receive/propose reorder, proposal/execution reorder, wrong-base, stale-profile, missing-model, missing-live-engine, unsupported-capability, fallback-substitution, and claim-overreach fixtures. r[molten.consensus.fast_path_acceleration.compatibility] r[molten.consensus.fast_path_acceleration.base_prerequisites] r[molten.consensus.fast_path_acceleration.nonclaims]

## Phase 2: Extension conflict and normalized port boundaries

- [x] [serial] Add a versioned extension-owned pure conflict-classifier contract bound to application and command schemas, with conservative unknown handling and no engine/runtime handles. r[molten.consensus.fast_path_acceleration.conflict_binding]
- [x] [parallel] Keep extension outcomes normalized and engine-private while binding both paths to one canonical command/session/group/generation/epoch and policy/authority/resource cohort. r[molten.consensus.fast_path_acceleration.dual_path]
- [x] [parallel] Add positive independent-command and fallback fixtures plus negative false-non-conflict, schema drift, unresolved alias/range, identity mismatch, duplicate application, and engine-internal leakage fixtures. r[molten.consensus.fast_path_acceleration.conflict_binding] r[molten.consensus.fast_path_acceleration.dual_path]

## Phase 3: Live acceleration shell and recovery

- [ ] [serial] [depends:fabric-consistency-service-runtime] Implement the supervised fast-path shell over admitted transport, durable state, time, membership, placement, fencing, resource, and base-engine ports without changing extension state semantics. r[molten.consensus.fast_path_acceleration.dual_path]
- [ ] [depends:fast-path-acceleration-shell] Implement same-view superquorums, all-active-proposer promises, original-path fallback, independent acceleration views, recovery-set agreement, recovery/no-op markers, accepted-set carry-forward, and recovery-before-new-view admission. r[molten.consensus.fast_path_acceleration.recovery]
- [ ] [parallel] Add static-membership three-replica and five-replica service profiles and explicit denial for dynamic membership, leadership transfer, Byzantine faults, interactive transactions, cross-group atomicity, and unsupported read/command classes. r[molten.consensus.fast_path_acceleration.compatibility] r[molten.consensus.fast_path_acceleration.nonclaims]

## Phase 4: Adaptive routing and evidence

- [ ] [serial] Define typed Nickel routing profiles with named observation windows, attempt/probe bounds, resource thresholds, topology inputs, conflict observations, and backoff behavior; implement a pure decision core and thin telemetry shell. r[molten.consensus.fast_path_acceleration.adaptive_policy]
- [ ] [parallel] Emit bounded profile/group admission, fast-commit range, fallback, recovery, view/epoch, aggregate health/resource, and benchmark evidence without per-message authority receipts. r[molten.consensus.fast_path_acceleration.evidence]
- [ ] [parallel] Add operator status and dry-run enable/disable workflows that distinguish base-path health, fast-path health, three-node availability limits, current routing decision, recovery state, resource use, evidence refs, and non-claims. r[molten.consensus.fast_path_acceleration.evidence] r[molten.consensus.fast_path_acceleration.nonclaims]

## Phase 5: Simulation, live failure, and performance admission

- [ ] [serial] [depends:fabric-whole-system-simulation] Run the same acceleration core through deterministic simulation for conflict, fallback, mixed-view, leader-failure-after-reply, stale-conflict, partition, quorum loss, crash/restart, interrupted recovery, cascading recovery, resource exhaustion, cancellation, and drain schedules. r[molten.consensus.fast_path_acceleration.production_admission]
- [ ] [depends:fast-path-acceleration-recovery] Add distinct-process live tests for fast/original convergence, original-only equivalence, partitions, proposer crash, durable restart, recovery markers, stale-epoch fencing, and three-node/five-node availability. r[molten.consensus.fast_path_acceleration.production_admission] r[molten.consensus.fast_path_acceleration.validation]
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
  - the RTT-bound environment needed for task 14's benefit claim.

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
