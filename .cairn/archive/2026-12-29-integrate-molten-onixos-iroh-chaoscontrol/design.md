## Context

This change wires Aspen/Molten into the Cross-Repo Rising-Tide 100x-Better-Than-K8s architecture across three repositories:
- `onixcomputer/onix-modules`: upstream `modules/iroh-fleet.ncl` (`onix/iroh-fleet`) and extended `modules/molten-node.ncl` (`raft_quic`, `snapshot_storage`, `chaoscontrol_probe`).
- `brittonr/chaoscontrol`: `contracts/onixos-fleet-cohort/profile.ncl` (`chaoscontrol.onixos-fleet-cohort-profile.v1`), `fixtures/valid/aspen-fleet-3node.ncl`, and `workflows/scripts/run-onixos-cohort.nu`.
- `brittonr/aspen`: `crates/molten-raft-runtime`, `workflows/molten-chaoscontrol-gate.ncl`, and `benchmarks/molten-100x/`.

## Decisions

1. **5-node Lattice ChaosControl Gate (`workflows/molten-chaoscontrol-gate.ncl`)**:
   - Uses the exact typed Lattice Nickel workflow schema validated by `lattice import --check`, `lattice import`, and `lattice authority inspect`.
   - Fans out from Preflight into two parallel arms: Arm 0 executes `cargo test --locked -p molten-raft-runtime` (live Iroh QUIC + Redb), Arm 1 invokes ChaosControl's cohort runner against `contracts/onixos-fleet-cohort/profile.ncl` and emits `kiln.failure-trace.v1` on violation or missing artifacts.
   - Collect-merges into a fail-closed verdict gate outputting `MOLTEN_CHAOSCONTROL_GATE_VERDICT=PASS|ARTIFACT_BUILD_REQUIRED|FAIL`.

2. **Fail-Closed Readiness Assertions in `benchmarks/molten-100x/`**:
   - Adds `onixos_iroh_chaos` configuration in `contract.ncl` and `cohort.ncl`.
   - Adds `OnixOsIrohChaosReport` with a sequence invariant in `report-contract.ncl` so `claim_status == "verified"` is impossible unless `onixos_modules_status == "verified"`, `iroh_transport_status == "live_verified"`, AND `chaoscontrol_gate_status == "live_verified"`.
   - Preserves all existing ratchets (`7/7` `#![no_std]` pure cores, `>=100` `molten-raft-core` tests, `>=4` `molten-raft-runtime` tests, `vein` seam bound, `trace-lab` honest non-claim, BLAKE3 `trusted_tools` and `report_digest`).

## Risks / Trade-offs

- Cross-repo checkout paths may vary across developer machines; `cohort.ncl` and the Nushell scripts check both ephemeral worktree paths and canonical `~/git/...` paths, falling back honestly to `pending_migration` when absent.
