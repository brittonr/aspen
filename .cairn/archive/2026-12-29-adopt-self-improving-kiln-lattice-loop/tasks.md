## Phase 1: Kiln claim-unit manifest

- [x] [serial] Create `.cairn/claim-units.ncl` (`schema_version = 1`) declaring narrow exclusive claim units, generated build/policy artifacts, and shared-append files for Aspen/Molten; verify with `nickel typecheck` and `nickel export`. r[molten.workflow_assurance.claim_units]

## Phase 2: Deterministic 100x benchmark suite

- [x] [serial] Create `benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}` with BLAKE3 trusted-tools pinning, 7-core `#![no_std]` purity verification, `molten-raft-core` + `molten-raft-runtime` unit test pass rate and wall time measurement, `vein` cross-repo seam scanning, and honest `unavailable_lab_tool` non-claim reporting for `trace-lab`. r[molten.workflow_assurance.benchmark_suite] r[molten.workflow_assurance.honest_lab_non_claim]
- [x] [serial] Execute `nu benchmarks/molten-100x/run.nu` against the live worktree and confirm fail-closed `report-contract.ncl` validation passes. r[molten.workflow_assurance.benchmark_suite]

## Phase 3: Typed Lattice workflows, leaf helpers, and prompts

- [x] [parallel] Author `workflows/molten-100x-verify.ncl` (7-node parallel DAG) and `workflows/scripts/molten-verify-{preflight,hygiene,raft,benchmarks,tracelab,verdict}.nu`. r[molten.workflow_assurance.lattice_dags]
- [x] [parallel] Author `workflows/molten-hillclimb.ncl` (6-node Pareto loop), `workflows/scripts/molten-hillclimb.nu`, and `workflows/prompts/molten-hillclimb-worker.md`. r[molten.workflow_assurance.lattice_dags]
- [x] [parallel] Author `workflows/molten-arena.ncl` (12-node multi-model arena), `workflows/scripts/molten-arena.nu`, and `workflows/prompts/molten-arena-{candidate,judge,graft}.md`. r[molten.workflow_assurance.lattice_dags]
- [x] [parallel] Author `workflows/molten-factory-loop.ncl` (11-node outer factory loop) and `workflows/scripts/molten-factory-loop.nu`. r[molten.workflow_assurance.lattice_dags]
- [x] [serial] Validate all four workflow `.ncl` files with `nickel typecheck`, `lattice import`, and `lattice authority inspect`. r[molten.workflow_assurance.lattice_dags]

## Phase 4: Cairn validation

- [x] [serial] Author `.cairn/changes/adopt-self-improving-kiln-lattice-loop/` (`metadata.json`, `proposal.md`, `design.md`, `tasks.md`, `specs/workflow-assurance/spec.md`) and validate against Aspen's pinned Cairn policy. r[molten.workflow_assurance.claim_units] r[molten.workflow_assurance.lattice_dags]

## Verification (2026-12-29, archive closeout @ c2c5de30c)

- Removed hardcoded `/home/brittonr/...` path defaults from `benchmarks/molten-100x/cohort.ncl` and `workflows/scripts/molten-factory-loop.nu` (replaced with environment-variable and repo-relative sibling defaults; `0` `/home/brittonr` leaks).
- `nickel typecheck` and `nickel export --format json` pass on `benchmarks/molten-100x/cohort.ncl`; `nu --ide-check 10` passes on `workflows/scripts/molten-factory-loop.nu`; `lattice import --check workflows/molten-factory-loop.ncl` passes (11 nodes, 10 edges).
- `nu benchmarks/molten-100x/run.nu` passes fail-closed against `report-contract.ncl` (`MOLTEN_100X_BENCH_VERDICT=PASS`, `7/7` pure cores PASS, `172` Raft tests passed / `0` failed, honest `unavailable_lab_tool` / `non_claim` preserved for `trace-lab`).
- `cairn validate --strict` passes; synced and archived before `integrate-molten-onixos-iroh-chaoscontrol`.
