# Tasks

- [x] [parallel] r[molten.onixos_iroh_chaos.gate_workflow] Author `workflows/molten-chaoscontrol-gate.ncl` and pure Nushell helpers `workflows/scripts/molten-chaoscontrol-{preflight,raft,cohort,verdict}.nu` enforcing Iroh relay loss, asymmetric partition, leader kill, and snapshot integrity with `kiln.failure-trace.v1` emission on violation.
- [x] [parallel] r[molten.onixos_iroh_chaos.benchmark_readiness] Extend `benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}` with fail-closed OnixOS + Iroh transport + ChaosControl gate readiness assertions while preserving all existing passing checks.
- [x] [serial] r[molten.onixos_iroh_chaos.gate_workflow] Verify `nickel typecheck`, `lattice import --check`, `lattice import`, `lattice authority inspect`, and `nu --ide-check 10` across all new workflow and script artifacts.
- [x] [serial] r[molten.onixos_iroh_chaos.benchmark_readiness] Execute `nu benchmarks/molten-100x/run.nu` (`MOLTEN_100X_BENCH_VERDICT=PASS`) and validate `.cairn/changes/integrate-molten-onixos-iroh-chaoscontrol/` with `cairn validate --strict` and `cairn gate`.
