# Consensus fast-path hazard model

Aspen includes a bounded crash-fault model for consensus fast-path composition.
The model is not a live engine and cannot select a production profile.

## Reference cohort

The design reference is `Jetpack: Consensus Made Generally Fast`, OSDI 2026.
The artifact reference is `stonysystems/jetpack` commit `c03e318ec355b11edd42aac56c68d0765f88d1d2` under MIT terms.

Aspen independently expresses its profile, transitions, schedules, and invariants. The authoritative bounded TLA+ source is [`verification/tla/ConsensusFastPath.tla`](../verification/tla/ConsensusFastPath.tla): per-replica acceptance logs, reordered client requests, superquorum acknowledgement counting and quorum-limited view-change recovery. The combined `consensus-fastpath-model-parity` check executes pinned TLC, TLA-ts and Dive against a three-replica/two-command/three-view instance and a four-replica/two-command/two-view instance (the one where recovery-quorum intersection is load-bearing), plus missing-promise, insufficient-superquorum and small-recovery-quorum mutants; parse-only acceptance is not parity. This package is blocked and not wired into production Raft, which has a [separate model](raft-tla.md). See [the property/fault mapping, exact commands, integration and evidence status](consensus-fastpath-tla.md).
External TLA+, Quint or Veil results and benchmarks do not prove Aspen behavior or performance. Internal Rust/CLI/schema names remain `molten`.

## Profile and quorum boundary

`config/consensus-fastpath/profile.ncl` defines three-replica and five-replica profiles.
Both profiles bind one base model, conflict contract, source cohort, finite bounds, invariants, and non-claims.

The model derives a majority and a three-quarter superquorum.
The three-replica superquorum needs every replica.
One failed replica can leave the original majority path available while the fast path is unavailable.

Live and production selections fail contract or Rust admission.
Unknown references, fault models, bounds, ordering guarantees, and claim profiles also fail closed.

## Conflict boundary

The extension owns the versioned conflict contract.
Distinct canonical keys can be independent when neither response uses shared state.

The following inputs conservatively use the original path:

- unknown schemas or operations
- aliases
- ranges and predicates
- preconditions
- response dependencies
- analysis failures

A false positive loses a fast opportunity.
A false negative can break command ordering and is therefore an invariant failure.

## Stable-view boundary

A modeled fast commit needs all of these facts:

- one canonical operation identity on both paths
- matching acceleration and base views
- one same-view superquorum
- a compatible promise from every active original-path proposer, which has itself acknowledged the operation in that superquorum
- a conflict-free classification

Mixed-view acknowledgements never combine.
Missing promises, a proposer absent from the acknowledgers, conflicts, identity drift, or insufficient acknowledgements use the original path.
Convergence applies and replies to one session operation at most once.

## Recovery boundary

A base-view change pauses fast admission.
Recovery targets the last normal acceleration view.

The next normal view starts only after these actions:

1. Agree on a recovery set that preserves every accepted command.
2. Commit the recovered commands through the original path.
3. Commit a recovery marker, including an explicit marker for an empty set.
4. Resume with matching base and acceleration views.

Interrupted and cascading recovery cannot drop previously accepted commands.
Recovered commands must precede conflicting new-view work.

## Fault corpus

The bounded corpus names these schedules:

- non-conflicting fast commit
- conflict fallback
- original-only operation
- view-straddled acknowledgement
- missing proposer promise
- leader failure after fast reply
- stale conflicting predecessor
- partition and quorum loss
- interrupted and cascading recovery
- replica restart and rejoin
- duplicate convergence

The model checks recoverability, conflicting predecessors, committed order, execution order, conflict order, applications, and replies.
Counterexample reduction keeps the causal prefix through the first violation.

The TLA+ instance and the Rust fault corpus have different finite bounds and are not interchangeable coverage claims. The [model notes](consensus-fastpath-tla.md#hazard-to-property-mapping) map all six profile invariant names and each boundary above to named checks, identifying original-engine ordering, canonical identities, conservative classification, abstract message absence and retained restart state as assumptions/abstractions rather than live-system proofs. Recovery progress is checked only under the stated weak-fairness assumption; permanent-partition liveness is not claimed.

`verification/tla/ConsensusFastPath.qnt` and `tests/fastpathquint.rs` separately replay the real pure recovery, admission and ledger functions, including rejected transitions and a patch-mutated Rust mixed-view guard in an isolated source build. This bounded API-conformance lane does not replace TLC/TLA-ts, establish TLA+/Quint equivalence or implement a second consensus engine. Optional Veil remains unselected; no Lean result is synthesized.

## Acceleration descriptor boundary

The open change `add-consensus-fast-path-acceleration` adds pure kernels for a future acceleration profile under `molten_fastpath_core::acceleration`. They are default-off and production-denied, and they contain no live shell.

- **Descriptor.** [`config/consensus-fastpath/acceleration-contracts.ncl`](../config/consensus-fastpath/acceleration-contracts.ncl) types a descriptor that binds the acceleration identity and generation to the exact base engine `raft`/`live-raft-static-v1` and its implementation ref. It also binds the compatibility cohort, conflict-classifier contract, quorum and recovery obligations, static crash-fault capabilities, replicas and placement, environment, resource bounds, routing profile, evidence refs, enablement, fallback, rollback posture, and the required non-claims. Every field is required and none has a default. The checked descriptors in [`acceleration-profile.ncl`](../config/consensus-fastpath/acceleration-profile.ncl) are disabled and scoped to model or simulation. [`negative-acceleration.ncl`](../config/consensus-fastpath/negative-acceleration.ncl) holds fixtures that must fail.
- **Composite admission.** `compose::admit_acceleration` returns `BaseOnly` when nothing is selected, and only `Admitted` emits fast-path traffic. It denies, or falls back when typed policy permits, for any of these:
  - a silently defaulted selection, or an unknown, stale, or disabled descriptor;
  - incomplete evidence;
  - a wrong base, membership, command domain, or environment;
  - a base without a live engine;
  - base receive/propose/execute reordering;
  - unsupported capabilities, fallback substitution, or claim overreach.

  Only unavailability (disabled, stale, or evidence-incomplete) may fall back.
- **Production boundary.** Live and production selections always deny. Production reads the base decision through `warrant::BaseProductionAdmissionPort`. The shell binds that port with `fabric_consistency::fastpath::RegisteredBaseProduction`, which answers from the live Raft decision of `admit-live-raft-production-cohort` (`fabric_consistency::raft::production_admission_decision`). That decision denies today, so the port returns `DecisionDenied`; `UnreceiptedBaseProduction` is the pure binding with no decision source.
- **Production verdict.** `verdict::decide_production` is the acceleration's own fail-closed decision. It admits one exact descriptor ref in one declared, non-loopback environment only when all of these bind:
  - the base decision receipt;
  - accepted evidence for every `ProductionEvidenceClass`, where the hazard-model, simulation and conflict refs equal the descriptor's own;
  - a benchmark verdict that meets both its non-regression and benefit thresholds;
  - the descriptor's rollback posture;
  - an `OperatorApprovalReceipt` (mirroring `ConsensusEngineOperatorApproval`) that accepts exactly the verdict's threshold policy, names the descriptor, environment and failure model, reviews exactly the presented refs, and is valid at the evaluation time within a 30-day window.

  Every other input denies with a typed `ProductionIssue`. `compose::admit_acceleration` feeds the verdict no descriptor ref, evidence, benchmark verdict or approval, so even an admitted base decision leaves every production selection denied.
- **Experimental harness selection (operator decision D1).** `SelectionMode::ExperimentalLoopbackHarness` is compiled only under the `molten-fastpath-core/test-fixtures` feature and admits only in the `loopback-experimental-v1` environment. No production build can name it, and the model profile denies it like any live selection.
- **Conflict contract.** `charter` binds a closed, pure classifier (`point-key-v1`) to exact application and command schemas. Schema drift, unresolved shapes, an invalid contract, and an over-bound in-flight set all fall back. Independence only permits a fast attempt; it never grants a commit. The fixture verifier reports false non-conflicts.
- **Dual paths.** `tether` binds the fast and original paths to one canonical operation, which includes the fencing epoch, and names any field that differs. It delivers one normalized outcome per session operation and keeps the winning path, proposer, and views engine-private.

## Evidence and non-claims

Canonical readback records the profile, source revision, finite coverage, first divergence, invariant results, and unexplored alternatives.
A repro bundle keeps the minimized model schedule and expected violation.

These artifacts are model evidence only.
They do not prove the external artifact, live transport, durability, timing, production linearizability, throughput, latency, Byzantine tolerance, transactions, arbitrary predicates, or release readiness.
