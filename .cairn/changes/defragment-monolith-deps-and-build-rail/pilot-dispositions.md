# Detached Pilot Dispositions (`defragment-monolith-deps-and-build-rail`)

Recorded date: `2026-12-10`
Base revision: `71eb332449d377ebcc991259ad7c6d30ea9b2528`
Requirement: `r[molten.evidence_gates.canonical_wasm_ref_and_tracey_sync]`

This document records the explicit reviewed dispositions for the two remaining detached
pilots in the Aspen repository (`pilots/orchestration` and `spacewasm-pilot`), following the
Phase 1 retirement of the Wasmtime 33 `component-rpc` / `component-rpc-telemetry` pilot.

---

## 1. `pilots/orchestration`

- **Disposition**: **Archive / Extract Out of Root Repository** (do not graduate into the root
  Aspen workspace as-is; keep completely decoupled from root `Cargo.toml` and `flake.nix`
  until archived out into a dedicated archival repository or removed after snapshot archive).
- **Observed state**:
  - Standalone Cargo workspace (`pilots/orchestration/Cargo.toml`) with its own separate
    `pilots/orchestration/Cargo.lock` pinning an older dependency cohort (`wasmtime 45.0.0`,
    `iroh 1.0.0`, `redb 4.1.0`, `preserves 5.0.0-rc.7`) that diverges from the root
    workspace's `wasmtime 49.0.5` + `iroh 1.5.0` closure.
  - Carries standalone `default.nix`, `check_boundaries.py`, and POSIX shell scripts
    (`scripts/verify.sh`, `scripts/demo.sh`) that are outside the root workspace's Rust/Nushell/
    Nickel/Nix portability policy and outside `nix flake check`.
  - Historical reference-scheduler patch remains pinned to Molten commit
    `bb6f3830ee7327da9875ea85a8c8e25697eddc35` (not applied to mainline), and its optional
    `pure-net-eval/v1` workload remains under an explicit performance **NO-GO**.
  - `pilots/orchestration/README.md` explicitly states that neither workload is a production
    release, HA controller, or registered Molten native system extension.
- **Action plan**:
  1. Do not add `pilots/orchestration` to root `Cargo.toml` workspace members, `flake.nix`
     checks, or the root dependency closure.
  2. When ready to clean the root tree in a dedicated archival follow-up, archive
     `pilots/orchestration/` (preserving its provenance record `pilots/orchestration/source.ncl`
     and `docs/standalone-batch-orchestration.md` pointer) into a standalone archive repository
     and delete the stale third lockfile from the Aspen root tree.
  3. Any future batch-orchestration capability in Aspen must be built directly on the root
     workspace's Wasmtime 49 + Iroh 1.5+ vertical shell crates (`molten-runtime-shell`,
     `molten-transport-shell`) rather than resurrecting this detached lockfile.
- **Non-claims**: Recording this disposition does not delete `pilots/orchestration/` in Phase 1
  and does not claim that `pure-net-eval/v1` or the standalone batch controller is production-ready.

---

## 2. `spacewasm-pilot` (`src/spacewasm/`, `src/cli/runtime/pilots/spacewasm.rs`, `config/spacewasm/`)

- **Disposition**: **Retain as Isolated Optional Extension Candidate (Graduate into Dedicated
  Optional Crate During Phase 2; Do Not Promote to Default)**.
- **Observed state**:
  - Opt-in Cargo feature `spacewasm-pilot = ["dep:spacewasm"]` pointing to Apache-2.0 NASA
    `spacewasm` (`e24cf09355a90497148eb5029fdb8e3400bd63e3`), which introduces **zero**
    duplicate Wasmtime, Cranelift, or Redb major versions into `Cargo.lock`.
  - Differential evidence binds the active manifest-selected `wasmtime 49.0.5` cohort
    (`docs/spacewasm-core-pilot.md`), and all 12 accepted `molten.spacewasm_core.*`
    requirements carry compiled `r[impl ...]` and `r[verify ...]` markers under
    `src/spacewasm/`.
  - Compiled and test-exercised hermetically in `nix/feature-matrix.nix` as an isolated
    optional feature, with fail-closed isolation preventing default, Wasmtime, or Component
    Model paths from falling back to the pilot.
- **Action plan**:
  1. Keep `spacewasm-pilot` strictly optional (never default, never production-admitted by
     virtue of compilation or fixture smoke tests).
  2. During Phase 2 vertical shell extraction, relocate `src/spacewasm/` and
     `src/cli/runtime/pilots/spacewasm.rs` out of root `src/` into a dedicated optional
     workspace crate (e.g., `crates/molten-spacewasm-extension`) wired behind the existing
     `spacewasm-pilot` feature so root `molten` stays a thin facade while preserving all 12
     compiled `molten.spacewasm_core.*` traceability markers and `checks.feature-matrix`
     coverage.
  3. Any future promotion beyond optional pilot status requires its own dedicated Cairn change
     with live-host qualification and signed external Mantle/Octet/ChaosControl publication
     receipts.
- **Non-claims**: Retaining `spacewasm-pilot` for Phase 2 extension-crate isolation does not
  claim production readiness, general WASM2/Component Model support, or replacement eligibility
  for Wasmtime 49.
