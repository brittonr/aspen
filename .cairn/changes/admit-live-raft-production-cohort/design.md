## Context

`r[molten.fabric_consistency.production_admission]` requires that production admission be denied until accepted evidence covers the full live failure model "within the exact declared environment", and permits the registry to mark an engine production-admitted "only for that scope" after "policy and operator approval". Tracey classifies it as accepted but unestablished.

The code had no way to express that scope:

- `plan_live_replica_start` hard-coded `production_admitted: false`, and `plan_replica` re-forced it on recovery.
- Six consumers each rejected `production_admitted == true` independently:
  - `reliability/service/setup/launch.rs`;
  - `reliability/service/recipe/validation.rs`;
  - `collaborationscope/native/runtime/config/validation.rs`;
  - `collaborationscope/process/child.rs`;
  - `reliability/readiness/mod.rs`, which wrote `false`;
  - `reliability/import/evidenceproof.rs`.
- The engine registry (`molten-coordination-core` `roster/engine`) listed only the in-process model (`model-only-denied-production`), a leaderless diagnostic and a disabled fixture. `admit_consensus_engine` denies `production` unless a descriptor is `admitted-production`, which none is.

The archived liveness repair (`2026-11-28-repair-live-raft-liveness-safety-and-transport-auth`) produced loopback distinct-process evidence and explicitly disclaims cross-host qualification and production readiness.

The operator decided on 2026-11-29 (decision 1) to build production admission as a typed, fail-closed policy that stays default-off and production-denied, with no artifact claiming production admission.

## Decisions

### Decision: Register live Raft as policy-gated, not admitted

**Choice:** Add a `raft` / `live-raft-static-v1` descriptor (implementation `live-raft-static-v1`) to the default registry with the new status `policy-gated-denied-production`. Its evidence refs name the archived loopback runs. It carries no engine conformance receipt, so even non-production registry admission reports the missing conformance. The shell's `LIVE_RAFT_IMPLEMENTATION_PROFILE` and `LIVE_RAFT_ALGORITHM_PROFILE` now alias the kernel constants.

**Rationale:** The registry gate keeps denying `production` for every descriptor, because none is `admitted-production`. The new status distinguishes "deniable unless an environment policy and approval admit it" from model-only and experimental engines, which the decision refuses to admit at all.

### Decision: A pure decision over typed policy, approval and evaluation time

**Choice:** `decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput)` returns a `ConsensusEngineProductionAdmissionDecision`: a canonical receipt with decision, descriptor, environment, optional policy and approval refs, evaluation time, diagnostics and checks, plus `is_admitted()`. It admits only when all of the following hold:

- the descriptor is enabled and policy-gated;
- the environment is declared, so neither empty nor `model`;
- the policy names the exact profile, version, implementation and environment, binds an accepted evidence ref for every class in `PRODUCTION_EVIDENCE_CLASSES` (the spec's fourteen evidence kinds), and declares a supported rollback posture;
- the approval names that policy ref, the exact descriptor ref, the environment and the policy's failure-model ref, and exactly the policy's evidence refs;
- the evaluation time lies in `[approved_at, expires_at)`, and that window does not exceed the policy's `max_approval_seconds`.

A missing policy, missing approval, approval without a policy, or missing evaluation time each deny.

**Rationale:** Every input is explicit, so the decision is deterministic and replayable from its receipt. Binding the descriptor ref pins the exact implementation identity and profile version. Binding the policy ref pins the environment, failure model and evidence set. The bounded window makes a stale approval deny.

### Decision: The kernel parses approvals and never builds them

**Choice:** `parse_consensus_engine_production_policy` and `parse_consensus_engine_operator_approval` are the only public entry points. Neither the kernel nor the shell has a value builder for an approval. The tests build synthetic values under `cfg(test)`. `checks.consensus-production-admission-policy` fails if any source file outside the parser and its test builders names the approval record.

**Rationale:** An approval can then only arrive as a value an operator produced. No production path can mint one.

### Decision: Nickel authors the registration; no environment is declared

**Choice:** `config/consensus-production-admission/contracts.ncl` types the registration and its environment policies:

- exact engine;
- `policy-gated-denied-production` status;
- `deny` default;
- the exact evidence-class list;
- declared environments distinct from `model` and `production`, with unique environments and policy ids;
- closed records, so an embedded approval is rejected.

`registration.ncl` declares `environment_policies = []`. The fixtures include one synthetic contract-positive policy, which is not part of the registration, and negative fixtures for:

- a default that admits;
- an admitted status;
- missing evidence;
- the model engine;
- an embedded approval;
- the reserved `production` environment;
- a duplicate environment.

The Nix check also diffs the Nickel evidence classes against the Rust constant.

**Rationale:** The operator authors the policy (H1). Until then the authored state is an explicit empty, deny-by-default registration rather than a placeholder environment.

### Decision: Plans carry the decision receipt; consumers accept only the bound denial

**Choice:** `ReplicaStartPlan` gains `production_admission_ref`. The start plan and recovery set `production_admitted` and the ref from `fabric_consistency::raft::production_admission_decision()`. That function decides for the registered live descriptor in the `production` scope with no policy, no approval and no evaluation time, so it denies.

`is_production_denial(admitted, ref)`, and its plan form `is_plan_production_denial(plan)`, are true only for exactly that denial. The six consumers call them:

- launch, recipe validation and the collaboration configuration check the plan;
- the collaboration child checks the running service's flag and ref;
- readiness reports `production_admitted` and `production_admission_ref` from the decision;
- evidence import requires the proof's pair to be the bound denial.

**Rationale:** Production status is now derived from one receipt instead of being hard-coded in two places and re-checked six ways. A plan or proof that claims production, or binds a substituted decision receipt, is refused. Behaviour today is identical, because every path denies.

## Risks / Trade-offs

- `ReadinessEvidence` and the readiness output gain `production_admission_ref`. With `deny_unknown_fields`, previously recorded readiness JSON without it no longer imports. No such evidence is checked in. The OnixOS rail forwards the producer's JSON, so fresh runs carry the field.
- The decision receipt ref changes whenever the live descriptor changes, which also changes the readiness proofs that bind it. This is intended: a proof binds the decision it was made under.
- The registry gains a fourth entry, which changes the registry ref and the control-registry byte-parity golden digest. Only the digest constant is updated; the other golden refs are unchanged.
- Approvals are content-addressed but not yet authenticated to an operator identity. No path loads them today, and authenticating approvals is an explicit blocked task before any source may load one.

## Blockers

- **H1:** the operator must declare the target environment (hosts, topology, LAN/WAN/RTT, failure model) and approve `live-raft-static-v1` for production in that scope. Cross-host evidence on real hosts must precede that approval.
- **H3:** the operator must accept the fast-path benchmark thresholds and approve the acceleration rollout. This is consumed by `add-consensus-fast-path-acceleration`, which builds on this decision.
- Until H1, this change stays open, and its last tasks and archive stay blocked.
