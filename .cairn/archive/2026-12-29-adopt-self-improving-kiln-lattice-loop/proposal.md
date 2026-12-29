## Why

Aspen/Molten is part of the cross-repo OnixResearch 100x self-improving software factory alongside Kiln and Mantle, but the `molten` branch had no narrow Kiln claim-unit manifest, no deterministic Nickel-contracted 100x assurance benchmark suite, and no typed Lattice workflow DAGs wiring `#![no_std]` purity checks, Raft consensus verification, cross-repo Vein seam audits, Pareto hillclimbing, multi-model architectural arenas, and Kiln work-queue/merge-train dispatch. Without those typed primitives, multi-agent work on Aspen/Molten cannot auto-scope narrow Kiln claims, cannot gate regressions with BLAKE3-pinned benchmark contracts, and cannot participate in the autonomous Kiln + Lattice + Labs loop.

## What Changes

- **Narrow Kiln claim-unit manifest (`.cairn/claim-units.ncl`):** declares `schema_version = 1` narrow exclusive claim units (`crates/*`, `src/*`, `tests/*`, `workflows`, `benchmarks`, `checks/*`, `verification/*`, `docs`, `scripts`, `tools/*`, `.cairn/changes/*`), generated build-plan/policy files excluded from overlap, and shared-append files (`Cargo.toml`, `flake.nix`, `src/lib.rs`, `crates/*/src/lib.rs`), unlocking Kiln's auto-scoper for Aspen/Molten Cairn changes.
- **Deterministic benchmark contract and runner (`benchmarks/molten-100x/`):** adds Nickel contracts (`contract.ncl`, `cohort.ncl`, `report-contract.ncl`) and pure Nushell runner (`run.nu`) with BLAKE3 trusted-tools pinning over `contract.ncl`, `cohort.ncl`, and `run.nu`. Measures:
  1. `#![no_std]` purity and zero forbidden shell dependencies across all 7 pure Molten cores (`molten-raft-core`, `molten-core`, `molten-coordination-core`, `molten-job-dag-core`, `molten-dataspace-core`, `molten-capability-authority-core`, `molten-runtime-admission-core`);
  2. `molten-raft-core` and `molten-raft-runtime` unit test pass rate and wall time;
  3. `vein` cross-repo seam count across `aspen`, `kiln`, and `mantle` when `vein` and peer repos are present;
  4. `trace-lab` TLA+ read-window checker hook over `verification/tla/` with honest `unavailable_lab_tool` / `non_claim` reporting when `trace-lab` is not installed on the host.
- **Typed Lattice orchestration DAGs (`workflows/`):** adds four zero-Python, zero-POSIX Lattice Nickel workflows backed by thin atomic Nushell leaf helpers (`workflows/scripts/*.nu`) and concise prompts (`workflows/prompts/*.md`):
  - `workflows/molten-100x-verify.ncl`: 7-node parallel verification DAG (`Preflight` -> 4 parallel arms -> `Collect Merge` -> fail-closed `MOLTEN_100X_VERDICT=PASS|FAIL`);
  - `workflows/molten-hillclimb.ncl`: 6-node Pareto hillclimb loop with BLAKE3 trusted-tools verification, disposable `onix-worktree-gc` worktrees, narrow `kiln_fence`, `decisions.tsv`, and `mneme` negative memory;
  - `workflows/molten-arena.ncl`: 12-node multi-model arena targeting architectural Molten Cairn breakthroughs (`fence-guest-placement-ownership`, `upgrade-multiplexed-iroh-mesh-transport`, `unify-live-fabric-control-and-data-plane`, `build-fabric-wasm-sdk-and-effect-runtime`);
  - `workflows/molten-factory-loop.ncl`: 11-node outer loop pulling `GET /v1/work?repo=brittonr/aspen&actionable_only=true&compact=true`, routing to arena or hillclimb, emitting `kiln.failure-trace.v1` on failures, and enqueuing verified winners into Kiln's merge train.

## Impact

- **Files**:
  - `.cairn/claim-units.ncl`
  - `.cairn/changes/adopt-self-improving-kiln-lattice-loop/{metadata.json,proposal.md,design.md,tasks.md,specs/workflow-assurance/spec.md}`
  - `benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}`
  - `workflows/{molten-100x-verify.ncl,molten-hillclimb.ncl,molten-arena.ncl,molten-factory-loop.ncl}`
  - `workflows/scripts/{molten-verify-preflight.nu,molten-verify-hygiene.nu,molten-verify-raft.nu,molten-verify-benchmarks.nu,molten-verify-tracelab.nu,molten-verify-verdict.nu,molten-hillclimb.nu,molten-arena.nu,molten-factory-loop.nu}`
  - `workflows/prompts/{molten-hillclimb-worker.md,molten-arena-candidate.md,molten-arena-judge.md,molten-arena-graft.md}`
- **Testing**: `nickel typecheck` across every `.ncl` contract and workflow; `lattice import` and `lattice authority inspect` across all four workflow DAGs; live execution of `nu benchmarks/molten-100x/run.nu`; Cairn lifecycle validation against Aspen's pinned policy.
- **Behaviour**: additive control-plane, benchmark, and orchestration artifacts only; zero changes to Molten runtime code, wire formats, or consensus state machines.
- **Non-claims**:
  - When `trace-lab` is absent from the host, `benchmarks/molten-100x/run.nu` and `molten-100x-verify` explicitly record `status = "unavailable_lab_tool"` and `claim_status = "non_claim"` rather than claiming TLA+ read-window verification occurred.
  - No live Kiln merge-train submission or multi-model arena execution against production branches is claimed by this adoption change.
