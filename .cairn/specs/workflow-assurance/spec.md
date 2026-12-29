# Workflow Assurance Specification

## Purpose

Defines the `workflow-assurance` capability.

## Requirements

### Requirement: Aspen declares a schema v1 Kiln narrow claim-unit manifest
r[molten.workflow_assurance.claim_units] The repository MUST provide `.cairn/claim-units.ncl` conforming to Kiln's `schema_version = 1` contract with typed `units`, `generated`, and `shared_append` string arrays covering Aspen/Molten's crates, workflows, benchmarks, docs, and `.cairn/changes/*`.

#### Scenario: Kiln auto-scoper evaluates Aspen claim units
- GIVEN `.cairn/claim-units.ncl` in the repository root
- WHEN `nickel typecheck` and `nickel export --format json` evaluate `.cairn/claim-units.ncl`
- THEN evaluation succeeds with `schema_version == 1` and non-empty `units`, `generated`, and `shared_append` lists.

### Requirement: Molten 100x assurance benchmarks pin trusted tools with BLAKE3 and validate fail-closed
r[molten.workflow_assurance.benchmark_suite] `benchmarks/molten-100x/` MUST provide typed Nickel contracts (`contract.ncl`, `cohort.ncl`, `report-contract.ncl`) and a pure Nushell runner (`run.nu`) with zero Python or POSIX files. The runner MUST compute BLAKE3 hashes over `contract.ncl`, `cohort.ncl`, and `run.nu`, verify `#![no_std]` purity and absence of forbidden shell dependencies across all seven pure Molten core crates, measure `molten-raft-core` and `molten-raft-runtime` unit test pass rate and wall time, measure `vein` cross-repo seams when available, and validate the emitted JSON report against `report-contract.ncl` via `nickel eval`.

#### Scenario: Running the benchmark runner emits a contract-valid sealed report
- GIVEN a clean Aspen/Molten worktree with `b3sum`, `cargo`, `nu`, and `nickel` available
- WHEN `nu benchmarks/molten-100x/run.nu --out <path>` runs
- THEN all seven pure cores pass `#![no_std]` checks, Raft unit tests achieve a 100% pass rate, a 64-hex BLAKE3 `trusted_tools.combined_blake3` and `report_digest` are emitted, and `report-contract.ncl` validation succeeds with `verdict == "PASS"`.

### Requirement: Unavailable lab tools emit honest non-claims rather than synthetic passes
r[molten.workflow_assurance.honest_lab_non_claim] When an external systems-lab verification tool such as `trace-lab` is not installed on the host, the benchmark runner and verification DAG MUST record `status = "unavailable_lab_tool"` paired with `claim_status = "non_claim"` and inventory the repository's TLA+ specifications under `verification/tla/`. `report-contract.ncl` MUST reject any report that pairs `unavailable_lab_tool` with `claim_status == "verified"`.

#### Scenario: Host lacks trace-lab binary
- GIVEN a host without `trace-lab` on `PATH`
- WHEN `benchmarks/molten-100x/run.nu` or `workflows/scripts/molten-verify-tracelab.nu` runs
- THEN the emitted receipt records `status = "unavailable_lab_tool"`, `claim_status = "non_claim"`, and the count of `.tla` and `.cfg` files under `verification/tla/`.

### Requirement: Aspen orchestration loops are typed Lattice Nickel DAGs with atomic Nushell helpers
r[molten.workflow_assurance.lattice_dags] Aspen/Molten MUST define four typed Lattice Nickel workflows (`workflows/molten-100x-verify.ncl`, `workflows/molten-hillclimb.ncl`, `workflows/molten-arena.ncl`, and `workflows/molten-factory-loop.ncl`) invoking compiled Rust CLIs and thin atomic Nushell (`.nu`) leaf helpers with zero Python or Bash scripts. Every workflow MUST pass `lattice import` and `lattice authority inspect`.

#### Scenario: Lattice imports and inspects all four Molten workflows
- GIVEN the four `.ncl` workflow definitions, their prompt files under `workflows/prompts/`, and leaf helpers under `workflows/scripts/`
- WHEN `lattice import` and `lattice authority inspect` run for each workflow
- THEN all four workflows import cleanly and emit `lattice.standalone-effect-authority.v1` authority manifests with explicit process and agent grants.
