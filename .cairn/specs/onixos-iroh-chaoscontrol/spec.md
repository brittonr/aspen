# Onixos Iroh Chaoscontrol Specification

## Purpose

Defines the `onixos-iroh-chaoscontrol` capability.

## Requirements

### Requirement: Typed Lattice ChaosControl Gate for Molten Raft QUIC over Iroh
r[molten.onixos_iroh_chaos.gate_workflow] Aspen/Molten MUST provide `workflows/molten-chaoscontrol-gate.ncl` and pure Nushell step scripts (`workflows/scripts/molten-chaoscontrol-{preflight,raft,cohort,verdict}.nu`) with zero Python or POSIX files connecting `molten-raft-runtime` to ChaosControl's `contracts/onixos-fleet-cohort/profile.ncl`, targeting Iroh relay loss, asymmetric partition, leader kill, and snapshot integrity invariants, and emitting a `kiln.failure-trace.v1` envelope on any violation or missing hypervisor artifact.

#### Scenario: Lattice validates and imports molten-chaoscontrol-gate
- GIVEN `workflows/molten-chaoscontrol-gate.ncl` and its four Nushell step scripts under `workflows/scripts/`
- WHEN `nickel typecheck`, `lattice import --check`, `lattice import`, and `lattice authority inspect molten-chaoscontrol-gate` run
- THEN all commands succeed and emit explicit process authority grants with zero Python or POSIX scripts.

#### Scenario: Missing ChaosControl hypervisor artifacts emit honest non-claim and failure trace
- GIVEN a host where ChaosControl's KVM hypervisor artifacts are not yet built
- WHEN `workflows/scripts/molten-chaoscontrol-cohort.nu` runs in live mode
- THEN it emits `kiln.failure-trace.v1` with the exact `nix build` remediation command and reports `artifact_build_required` instead of faking a live PASS.

### Requirement: Molten 100x Benchmarks Assert OnixOS, Iroh, and ChaosControl Readiness Honestly
r[molten.onixos_iroh_chaos.benchmark_readiness] `benchmarks/molten-100x/{contract.ncl,cohort.ncl,report-contract.ncl,run.nu}` MUST preserve all existing `#![no_std]`, Raft test, `vein` seam, `trace-lab`, and BLAKE3 checks while adding fail-closed `onixos_iroh_chaos_readiness` assertions that report `verified`, `live_verified`, `contract_ready_artifact_pending`, or `pending_migration` honestly.

#### Scenario: Running benchmarks/molten-100x/run.nu validates readiness against report-contract.ncl
- GIVEN an Aspen/Molten worktree with `molten-raft-runtime`, `workflows/molten-chaoscontrol-gate.ncl`, and upstream OnixOS/ChaosControl contracts present
- WHEN `nu benchmarks/molten-100x/run.nu` executes
- THEN all existing ratchets pass (`MOLTEN_100X_BENCH_VERDICT=PASS`), `onixos_iroh_chaos_readiness` is validated fail-closed by `report-contract.ncl`, and unbuilt hypervisor artifacts are honestly reported as `contract_ready_artifact_pending` / `partial_readiness`.
