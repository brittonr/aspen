## ADDED Requirements

### Requirement: Multi-host golden qualification is orchestrated via a reproducible empty-store Lattice CLI DAG
r[molten.testing_harness.lattice_golden_multihost_workflow] Aspen MUST orchestrate its golden qualification campaigns via a pinned `lattice` executable, isolated `data_dir` configuration (`workflows/lattice.ncl`), bound roots, explicit `effect_authority`, and exact CLI sequence (`lattice --config <config> import workflows/golden-multihost-fabric.ncl` → `lattice --config <config> authority inspect golden-multihost-fabric` → `lattice --config <config> run golden-multihost-fabric --output json`) invoking explicit compiled Rust atomic executables (`aspen`, `molten-harness`, `chaoscontrol-explore`, `chaoscontrol-replay`, including an `iroh-doctor`-inspired read-only `aspen verify net` / `molten-harness verify-net` network pre-flight diagnostic checking self-hosted relay reachability, NAT class, and direct-path upgrade) with zero Python or Bash multi-stage orchestration glue. Iteration across arms, barriers, bounded retries, failure-artifact retention, and pass/fail promotion gates MUST reside in the Lattice DAG, effect-free cassette replay and dev-only `patchbay` simulated-network runs MUST remain strictly segregated from fresh multi-host / NixOS-VM qualification evidence (only fresh execution on declared hosts/VMs supplies new evidence), and any failed or incomplete stage MUST halt promotion and retain complete raw diagnostics without relaxing thresholds.

#### Scenario: Empty-store Lattice workflow executes all arms freshly and distinguishes cassette replay
- GIVEN an empty isolated `data_dir` and a declared cohort running the exact candidate build
- WHEN `lattice --config <config> import workflows/golden-multihost-fabric.ncl`, `authority inspect golden-multihost-fabric`, and `lattice --config <config> run golden-multihost-fabric --output json` execute
- THEN all coupled arms complete freshly emitting binding-verified canonical evidence, while effect-free cassette replay verifies DAG determinism without emitting new host qualification evidence.

#### Scenario: Failed stage or soak gap halts Lattice promotion and retains full diagnostics
- GIVEN a planted stage failure or sampling gap exceeding bounds inside `golden-multihost-fabric`
- WHEN the Lattice promotion barrier evaluates the run
- THEN promotion halts fail-closed, no passing qualification bundle is emitted, and all raw diagnostic artifacts remain retained intact.

### Requirement: Downstream Kiln distributed backend passes live conformance and smoke verification against qualified Aspen
r[molten.testing_harness.kiln_distributed_backend_smoke] Aspen MUST include a dedicated downstream integration gate executing `OnixResearch/kiln`'s `aspen-molten-distributed-backend` conformance and smoke rail against the live qualified multi-host Aspen cluster (exercising replicated coordination leases, federated dataspace observations, and UCAN-authenticated workload dispatch), routing any discovered consumer/fabric friction upstream under the Cross-Repo Rising-Tide Mandate without local shims.

#### Scenario: Kiln distributed backend passes live multi-host conformance against Aspen
- GIVEN the live qualified multi-host Aspen cluster and pinned `OnixResearch/kiln` `aspen-molten-distributed-backend`
- WHEN the dedicated Kiln conformance/smoke gate runs
- THEN Kiln acquires fenced Raft leases, observes live dataspace facts, dispatches authenticated work across hosts, and records a canonical passing integration receipt.

#### Scenario: Unauthorized or mismatched-binding Kiln peer fails closed against live Aspen
- GIVEN a Kiln worker presenting an expired/ungranted UCAN token or mismatched protocol profile to the live Aspen cluster
- WHEN the negative Kiln integration control runs
- THEN Aspen denies the operation fail-closed with a canonical denial receipt.
