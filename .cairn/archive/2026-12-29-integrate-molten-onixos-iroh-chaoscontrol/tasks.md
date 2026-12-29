# Tasks

- [x] [parallel] r[molten.onixos_iroh_chaos.gate_workflow] Author `workflows/molten-chaoscontrol-gate.ncl` and pure Nushell helpers `workflows/scripts/molten-chaoscontrol-{preflight,raft,cohort,verdict}.nu` enforcing Iroh relay loss, asymmetric partition, leader kill, and snapshot integrity with `kiln.failure-trace.v1` emission on violation.
- [x] [parallel] r[molten.onixos_iroh_chaos.benchmark_readiness] Extend `benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}` with fail-closed OnixOS + Iroh transport + ChaosControl gate readiness assertions while preserving all existing passing checks.
- [x] [serial] r[molten.onixos_iroh_chaos.gate_workflow] Verify `nickel typecheck`, `lattice import --check`, `lattice import`, `lattice authority inspect`, and `nu --ide-check 10` across all new workflow and script artifacts.
- [x] [serial] r[molten.onixos_iroh_chaos.benchmark_readiness] Execute `nu benchmarks/molten-100x/run.nu` (`MOLTEN_100X_BENCH_VERDICT=PASS`) and validate `.cairn/changes/integrate-molten-onixos-iroh-chaoscontrol/` with `cairn validate --strict` and `cairn gate`.

## Verification & Non-Claim Record (2026-12-29, archive closeout @ c2c5de30c)

- Removed hardcoded `/home/brittonr/...` path defaults from `benchmarks/molten-100x/cohort.ncl`, `workflows/scripts/molten-chaoscontrol-cohort.nu`, and `workflows/scripts/molten-chaoscontrol-preflight.nu` (replaced with `CHAOSCONTROL_REPO` / `CHAOSCONTROL_REPO_ROOT` and repo-relative sibling defaults; `0` `/home/brittonr` leaks).
- `nickel typecheck benchmarks/molten-100x/cohort.ncl`, `nu --ide-check 10` on both modified Nushell scripts, `lattice import --check workflows/molten-chaoscontrol-gate.ncl` (5 nodes, 5 edges), and `nu benchmarks/molten-100x/run.nu` (`MOLTEN_100X_BENCH_VERDICT=PASS`) pass.
- **Explicit non-claim preserved**: `MOLTEN_CHAOS_DRY_RUN=1` remains the default in `workflows/scripts/molten-chaoscontrol-cohort.nu`, and no live KVM ChaosControl cohort execution exists on this revision; `workflows/scripts/molten-chaoscontrol-verdict.nu` maps dry-run/pending/unbuilt artifacts to exit `2` (`ARTIFACT_BUILD_REQUIRED`) and never emits a synthetic live `PASS`. This archive must not be read as a live KVM chaos claim.
- `cairn validate --strict` passes; synced and archived strictly after `adopt-self-improving-kiln-lattice-loop`.
