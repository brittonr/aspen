## Why

Aspen/Molten's Raft QUIC runtime (`molten-raft-runtime`) provides mutual-authenticated Iroh QUIC transport and Redb atomic ACID storage, and `onixcomputer/onix-modules` now provides upstream typed Nickel OnixOS modules (`modules/iroh-fleet.ncl` and `modules/molten-node.ncl`), while `brittonr/chaoscontrol` provides the 3-node OnixOS fleet cohort contract (`contracts/onixos-fleet-cohort/profile.ncl`). However, Aspen had no typed Lattice gate connecting `molten-raft-runtime` to ChaosControl's deterministic hypervisor cohort and no OnixOS + Iroh + ChaosControl readiness assertions in `benchmarks/molten-100x/`.

## What Changes

- **Typed Lattice ChaosControl gate (`workflows/molten-chaoscontrol-gate.ncl` + `workflows/scripts/molten-chaoscontrol-{preflight,raft,cohort,verdict}.nu`):** adds a 5-node zero-Python, zero-POSIX Lattice DAG connecting `molten-raft-runtime` to `contracts/onixos-fleet-cohort/profile.ncl`, enforcing Iroh relay loss (`relay-kill`), asymmetric partition (`asymmetric-partition`), leader kill (`leader-kill`), and snapshot integrity (`snapshot-integrity`) invariants, and emitting `kiln.failure-trace.v1` on any violation or missing hypervisor artifact.
- **Extended 100x benchmark contracts & runner (`benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}`):** preserves all existing passing checks (`no_std_purity`, `raft_tests`, `vein_seams`, `trace_lab`, BLAKE3 pinning) while adding `onixos_iroh_chaos_readiness` with fail-closed honesty invariants distinguishing live verification from `contract_ready_artifact_pending` and `pending_migration`.

## Impact

- **Files**:
  - `workflows/molten-chaoscontrol-gate.ncl`
  - `workflows/scripts/molten-chaoscontrol-{preflight,raft,cohort,verdict}.nu`
  - `benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}`
  - `.cairn/changes/integrate-molten-onixos-iroh-chaoscontrol/{metadata.json,proposal.md,design.md,tasks.md,specs/onixos-iroh-chaoscontrol/spec.md}`
- **Testing**: `nickel typecheck`, `lattice import --check`, `lattice import`, `lattice authority inspect`, `nu --ide-check 10`, live `nu benchmarks/molten-100x/run.nu` (`MOLTEN_100X_BENCH_VERDICT=PASS`), and `cairn validate --strict` + `cairn gate`.
- **Non-claims**: When ChaosControl KVM hypervisor artifacts (`chaoscontrol-vmm`, `net-vmlinux`, `initrd-molten-cohort-node`, `molten-cohort-disk-image`) are not built on the host, the gate and benchmark honestly report `contract_ready_artifact_pending` / `partial_readiness` and emit a `kiln.failure-trace.v1` remediation envelope rather than faking a live hypervisor PASS.
