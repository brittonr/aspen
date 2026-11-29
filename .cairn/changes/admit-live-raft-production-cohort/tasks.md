## Phase 1: Typed policy and pure decision (P1)

- [x] [serial] Register `raft` / `live-raft-static-v1` in the consensus engine registry (`roster/engine/production/live.rs`, `descriptor.rs`) with the status `policy-gated-denied-production`, loopback-only evidence refs, and no conformance receipt. Alias the shell's live Raft profile constants to the kernel's. r[molten.fabric_consistency.production_admission_decision]
- [x] [serial] Add the typed `ConsensusEngineProductionPolicy`, `ConsensusEngineOperatorApproval`, `ConsensusEngineProductionAdmissionInput` and `ConsensusEngineProductionAdmissionDecision`, the parse-only `parse_consensus_engine_production_policy` and `parse_consensus_engine_operator_approval` (`roster/engine/production/warrant.rs`), and the pure, fail-closed `decide_consensus_engine_production_admission` (`roster/engine/gate/production.rs`). r[molten.fabric_consistency.production_admission_decision]
- [x] [parallel] Author the Nickel registration and contracts (`config/consensus-production-admission/`) with no declared environment and a `deny` default, one synthetic contract-positive fixture, and negative fixtures for an admitting default, an admitted status, missing evidence, the model engine, an embedded approval, the reserved `production` scope, and a duplicate environment. Wire `checks.consensus-production-admission-policy` (`nix/consensus-production-admission.nix`). r[molten.fabric_consistency.production_admission_decision]
- [x] [parallel] Add the pure-core tests listed below. r[molten.fabric_consistency.production_admission_decision]
  - a synthetic policy and approval admit only their exact environment;
  - missing, mismatched (policy, descriptor, environment, failure model, evidence, window bound) and expired, not-yet-valid or unevaluable approvals deny;
  - model-engine and partial-evidence policies deny;
  - malformed policies and approvals are refused at parse;
  - a bounded Hegel property admits exactly inside the approval window.

## Phase 2: Shell consumption of the decision receipt (P2)

- [x] [serial] Add `ReplicaStartPlan.production_admission_ref`. Replace the hard-coded `production_admitted: false` in `plan_live_replica_start` and in `plan_replica` recovery with values read from `production_admission_decision()` (`src/fabric_consistency/raft/clearance.rs`), and carry the ref in `ScopedLiveReplica`. r[molten.fabric_consistency.production_admission_consumers]
- [x] [serial] Make the six consumers below accept only the bound denial through `is_production_denial` / `is_plan_production_denial`. r[molten.fabric_consistency.production_admission_consumers]
  - `reliability/service/setup/launch.rs`;
  - `reliability/service/recipe/validation.rs`;
  - `collaborationscope/native/runtime/config/validation.rs`;
  - `collaborationscope/process/child.rs`;
  - `reliability/readiness/mod.rs`, which now reports `production_admission_ref`;
  - `reliability/import/evidenceproof.rs`, which requires the bound denial.
- [x] [parallel] Add the shell tests below, and update every test plan fixture to bind the denial receipt. r[molten.fabric_consistency.production_admission_consumers]
  - start plans carry the denial receipt;
  - recovery re-derives a substituted plan's production fields;
  - the consumer check refuses promoted and rebound claims;
  - readiness import refuses a promoted or rebound proof.
- [x] [parallel] Document the decision, the registration and the derived status in `docs/distributed-system-fabric.md` and `docs/fabric-port-ownership.md`. r[molten.fabric_consistency.production_admission_consumers]

## Phase 3: Operator admission (blocked on H1)

- [x] [serial] Slice A: author the environment-declaration contract (`declaration.ncl`) and the `onix-home-lan-3vm-v1` declaration: three Cloud Hypervisor guests (`molten-vm-bd1`, `molten-vm-a1-1`, `molten-vm-a3-1`), one per physical host, on routed /24 VM subnets joined by static host routes over the one 192.168.1.0/24 LAN without NAT, with the RTT bound, clock assumption, failure model, out-of-model items and the 30-day approval window. Pin the approval operator in `operators.ncl`. Make `checks.consensus-production-admission-policy` recompute each declaration's ref and accept a policy only for a declared environment whose ref it binds. `registration.ncl` keeps `environment_policies = []`. r[molten.fabric_consistency.production_admission_decision]
  - The operator key in `operators.ncl` is a placeholder whose secret was discarded, so no approval can verify against it. The parent replaces `public_key_hex` with the clan-generated key before R.
- [x] [serial] Slice B: load the production-admission source (`src/fabric_consistency/raft/source/mod.rs`). An approval is accepted only in a `molten.consensus.signed-operator-approval.v1` envelope whose ed25519 signature over its canonical packed bytes verifies under the pinned operator key. The source must also verify the policy and the declaration hash, and the cohort must be exactly the declared members. The shell then decides for the declared environment, not `production`, with the admitted wall clock, once per service start. It pins and persists the receipt, and consumers re-derive it. Launch (start and recovered plans), recipe validation, readiness and evidence import accept only the bound denial or that pinned receipt. The collaboration-scope consumers stay denial-only. An expired approval fail-stops the service and blocks its restart. Add the CLI `reliability production-policy-export`, `production-approval-encode` and `verify-production-approval`. r[molten.fabric_consistency.production_admission_decision] r[molten.fabric_consistency.production_admission_consumers]
- [ ] [serial] [depends:H1] The operator declares the target environment (hosts, topology, LAN/WAN/RTT, failure model) and authors its environment policy in `config/consensus-production-admission/registration.ncl`, binding accepted evidence for each required class. r[molten.fabric_consistency.production_admission]
  - The declaration is authored (slice A). The environment policy waits on the evidence refs and the operator's approval step.
- [ ] [serial] [depends:H1] Run the cross-host three-node live Raft evidence (reliability harness or live rail) in the declared environment, and record the evidence refs the policy binds. Loopback and single-host evidence do not qualify. r[molten.fabric_consistency.production_admission]
- [ ] [serial] [depends:H1] Authenticate operator approval receipts to a reviewed operator signing identity. Then load the exported environment policy and an authenticated approval into `production_admission_decision`, with its evaluation time taken from an admitted clock. Until this lands, the shell has no policy or approval source. r[molten.fabric_consistency.production_admission_decision] r[molten.fabric_consistency.production_admission_consumers]
  - The signature check, the loader and the admitted clock landed in slice B. This stays open until the reviewed clan operator key replaces the placeholder pin and a signed approval exists.
- [ ] [serial] [depends:H1] Decide how a production-admitted plan reaches its consumers. Today launch, recipe validation and the collaboration runtime refuse anything except the denial by design. Add positive production-admission evidence for the declared environment, scoped to it alone. r[molten.fabric_consistency.production_admission]
  - The consumer design landed in slice B: a pinned receipt per start, re-derived by consumers, with the collaboration scope denial-only. The positive evidence for the declared environment is H1.

## Phase 4: Validation

- [ ] [serial] [depends:H1] Run focused tests, Clippy, Octet, `checks.consensus-production-admission-policy`, Tracey and strict Cairn validation with the environment admitted, then sync and archive. r[molten.fabric_consistency.production_admission] r[molten.fabric_consistency.production_admission_decision] r[molten.fabric_consistency.production_admission_consumers]

## Blocker

Operator decision 1 (2026-11-29) authorized this change to build production admission as a typed, fail-closed policy that stays default-off and production-denied. The same decision forbids any artifact from claiming production admission. Phases 1 and 2 implement that decision, and every path still denies.

The change stays open for these explicit inputs:

- **H1:** only the operator can declare the target environment (hosts, topology, LAN/WAN/RTT, failure model) and approve `live-raft-static-v1` for production in that scope. The approval requires cross-host evidence on real hosts first. Phases 3 and 4 are blocked on H1.
- **H3:** the operator must accept the fast-path benchmark thresholds and approve the acceleration rollout. `add-consensus-fast-path-acceleration` consumes this decision receipt for its production gate, and its positive admission also needs H1.

Do not substitute synthetic approvals, loopback evidence, or an in-process model for H1.

**Fast-path consumer (2026-11-29, integration).** `add-consensus-fast-path-acceleration` now reads this decision through `fabric_consistency::fastpath::RegisteredBaseProduction`, a shell adapter that implements the kernel's `BaseProductionAdmissionPort` over `production_admission_decision()`. A denying decision becomes `BaseProductionDenial::DecisionDenied`, and a request about another base engine has no receipt. An admitted decision would become a receipt bound to the decision ref, the registry descriptor ref and the decision's environment. The fast-path kernel still denies production acceleration until its own task 16 exists. No approval exists, so the adapter denies today.

## Verification (2026-11-29, P1 and P2)

- `aremote 'cargo test -p molten-coordination-core -p molten-raft-core'`: 49 and 59 passed. This includes the 6 new `roster::tests::clearances` tests, among them `hegel_approval_admits_exactly_inside_its_window`.
- `aremote 'cargo test -p molten --lib -- fabric_consistency raft reliability collaboration quorum'`: 279 passed, 1 ignored (pre-existing opt-in diagnostic). The run includes `start_and_recovery_plans_carry_the_production_denial_receipt`, `nonproduction_consumers_accept_only_the_bound_production_denial`, `readiness_proof_must_carry_exactly_the_production_denial`, and the recaptured `quorum::golden::control_registry_refs_match_the_pre_extraction_encoding`.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: clean, with zero findings, after repairing the earlier runs' findings (`engine/` file count, `launch.rs` `start` length, `raft`/`live` name repetition). The three renamed shell tests pass.
- `aremote 'MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check'`: exit 0.
- `anix build .#checks.x86_64-linux.{consensus-production-admission-policy,inherited-tracey-debt,molten-coordination-core-no-std,molten-raft-core-no-std}`: all built.
- `cairn gate proposal|design|tasks admit-live-raft-production-cohort` passed, and `cairn validate --strict` passed.
- `cargo fmt --all` and `nickel format` were run locally.

## Verification (2026-11-29, production cohort slices A and B)

- `aremote 'cargo test -p molten --lib -- fabric_consistency::raft::source evidenceproof production_admission pinned_admission'`: 23 passed. These include the signed-approval tests (wrong key, tampered bytes and signature, wrong policy ref, expired and not-yet-valid windows), the state-root pin tests, and the admitted evidence-import test.
- `aremote 'cargo test -p molten --lib -- fabric_consistency raft reliability collaboration quorum fastpath'`: 335 passed, 1 ignored (the existing opt-in diagnostic). `cargo test -p molten-coordination-core`: 49 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'` was clean. After the CLI harness part (`tests/parts/cliharness/p031`) was added, `cargo clippy -p molten --all-targets -- -D warnings` was also clean, and `cargo test -p molten --test cliharness production_` passed 2 tests.
- `anix build .#checks.x86_64-linux.consensus-production-admission-policy` and `.#checks.x86_64-linux.inherited-tracey-debt`: both built.
- `cairn validate --strict`: passed.
- `aremote 'cargo octet check --artifact-dir target/octet'` (default scope, every member, all targets): `Status: clean`, 0 findings, after the Octet repairs (the renames, `source/mod.rs`, the CLI folded into `deploying.rs`, full paths, and a bounded explicit stack for `canonical_json`). Re-run after those repairs: Clippy `--workspace --all-targets -D warnings` clean, 335 passed / 1 ignored on the wider lib filter, 2 cliharness, 49 `molten-coordination-core`, both `anix` checks built, strict Cairn valid.

## Slice C: NixOS coordination module (2026-11-29)

Slice C supports the Phase 3 deployment task. It does not complete any Phase 3 task, so no checkbox changes.

- **Module.** `nix/modules/molten-coordination.nix`, exported as `nixosModules.molten-coordination`, runs beside `services.molten` on the same state root and package. It has four units:
  - `molten-cohort-keys` (root oneshot);
  - `molten-coordination-authority` (oneshot): `reliability live-authority`, `provision`, `transport-key`, `node status`, `service init`;
  - `molten-coordination`: `reliability service serve`/`stop`, with declared `MemoryMax`/`TasksMax`/`LimitNOFILE` and the node unit's hardening;
  - `molten-coordination-renew.timer` (daily).

  Every CLI subcommand and flag was checked against `src/cli/ops/reliability/{mod,deploying,provisioning}.rs`. Production-admission files use slice B's state-root layout: `production-admission.json` plus `production-admission/{policy.preserves,environment.json,approval.json}`.
- **Renewal finding.** `reliability provision` refuses to replace installed authority (`authority/storage.rs`), and `service init` refuses a bootstrap bound to another grant (`operator/control.rs`). Every authority start therefore retires the root's four `identity/coordination-*.json` files and `coordination-bootstrap.preserves` before it issues a fresh grant. The transport key and the Raft durable state are kept, and a different installed transport key fails the unit.
- **Health finding.** Coordination admits the node's `health-receipt.preserves`, which only `molten node status` writes; `services.molten` never runs it. The authority unit runs `node status --state-root` before `service init`.
- **Status finding (out-of-slice fix).** Cohort-lowered grants allow `probe` but never `status`, so `reliability service status` always failed with "coordination grant denies status". `src/reliability/service/operator/lifecycle.rs` now requires the grant operation `probe` for `status`, which `status` already checked internally. The test `lowered_grant_admits_every_lifecycle_command_and_status_only_as_a_probe` (`recipe/cohorttests.rs`) covers it.
- `anix build .#checks.x86_64-linux.molten-coordination-module-eval`: built. It evaluates the module with and without a production-admission selection. It refuses partial selections, a missing cohort or seed, a seed given as a Nix path literal, `keysDir` outside `/run`, a second package, a disabled node and an invalid member name. It also checks the limits, the copied hardening, the dependencies, `PartOf` and the timer.
- `aremote 'cargo test -p molten --lib -- reliability::service::recipe::cohorttests'`: 5 passed, including the new test.
- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir target/octet'` (workspace-metadata profile, every default-scope member): clean, 0 findings.
- `anix build -L .#checks.x86_64-linux.nixos-vm-molten-coordination`: exit 0, test script 57.7 s. This is the VM check with 3 KVM guests, chosen over an eval-only check. Every member reached a quorum-ready `reliability service status`. The limits and copied hardening matched, the daily timer was active, and there was no production selection and no seed copy left. A renewal produced a different grant and quorum again. Stopping two voters made the third's status fail; restarting them restored quorum on all three. Two earlier runs failed: the first on the status and health findings above, the second on a `TimersCalendar` assertion in the test. The passing run's tree differs from this commit only by this line and the next.
- `cairn validate --strict` and `cairn gate tasks admit-live-raft-production-cohort`: rc 0, PASS.
- Docs: `docs/nixos-service-module.md` has a "Live Raft coordination module" section and validation paragraphs.
