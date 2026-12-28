## ADDED Requirements

### Requirement: Separately admitted molten.wasm.component.fabric.v1 world executes with independent host cancellation and exact offline replay
r[molten.wasm_component.admitted_fabric_effect_world] Aspen MUST preserve the import-free default `molten.wasm.component.v1`, the contract-only `molten.wasm.component.effects.v1` (`execution_admitted = false`), and prior hosted profiles untouched, and MUST add a separately admitted closed no-WASI Mantle world `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`) exposing bounded `dataspace`, `actor`, `state`, `blob`, `time`, and `telemetry` hostcalls on Wasmtime 49. Every hostcall MUST verify exact Basalt/UCAN grants, active `(generation, incarnation)`, monotone `sequence`, finite guest fuel/epoch, and cumulative memory/byte/call ceilings; MUST run every effectful host future under an independently operated host deadline and cancellation owner; MUST persist request reservation and terminal or `Uncertain` outcome before replay; MUST poison the guest session on post-reservation host failure or lost result without silent retry; and MUST replay offline with zero live adapters and zero authority grants, halting at the first divergence.

#### Scenario: Mantle-built guest executes all six Fabric interfaces and replays offline with zero live adapters
- GIVEN a Mantle-materialized Wasm component targeting `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`) with explicit UCAN grants for all six interfaces
- WHEN the host executes a live turn (persisting reservations and outcomes) and then replays the recorded effect log offline with zero live adapters and zero authority grants
- THEN offline replay reproduces byte-identical outputs, state refs, and receipts, and a tampered recorded response halts at the exact first divergence.

#### Scenario: Never-ready host future, lost post-submission result, WASI import, or missing grant fails safely
- GIVEN a guest invoking a never-ready host future, encountering a lost result after submission, declaring an ambient WASI import, lacking a capability grant, or exceeding cumulative memory/byte/call/fuel budgets
- WHEN admission or execution runs
- THEN ungranted, WASI, or over-budget calls deny before any effect runs, a never-ready future is cancelled within its independent host deadline, and any post-submission loss poisons the session and projects `Uncertain` without silent retry while `molten.wasm.component.effects.v1` remains `execution_admitted = false`.

### Requirement: Explicitly registered no_std aspen-sdk shares molten-preserves-core and builds via pinned Mantle
r[molten.wasm_component.official_aspen_sdk] Aspen MUST provide `#![no_std]` + `alloc` guest crates `crates/aspen-sdk` and `crates/aspen-sdk-macros` explicitly registered in `[workspace] members`, Octet `default_scope`, `[profile.release.package]`, `moltenOwnedCrates`, and `license-policy.tsv`, sharing `molten-preserves-core` directly so stateful actors require <50 LOC without hand-rolled allocators, Preserves codecs, or BLAKE3. Guest components MUST be compiled and packaged strictly through the pinned `OnixResearch/mantle` producer (never via an Aspen `wasm32-unknown-unknown` cross-build exception), exposed through the `dev build` workflow with verified Mantle bundle readback.

#### Scenario: Idiomatic <50 LOC aspen-sdk actor builds through pinned Mantle and matches host canonical identity
- GIVEN the reference `examples/aspen-actor-sdk/` actor written in <50 LOC using `#[aspen::actor]`
- WHEN built through pinned `OnixResearch/mantle` via `dev build` with verified bundle readback and executed on Aspen
- THEN its canonical packed Preserves outputs and BLAKE3 refs match host `molten-preserves-core` byte-for-byte within the admitted fuel/memory profile, and `crates/aspen-sdk` / `crates/aspen-sdk-macros` pass `checks.nextest`, `checks.octet-workspace`, and `checks.license-boundary`.

#### Scenario: Non-canonical guest output or loose non-Mantle component bytes are denied
- GIVEN a guest returning non-canonical, over-depth, or trailing-byte Preserves output, or loose `.wasm` bytes lacking a verified Mantle materialization bundle
- WHEN host admission or response decode runs
- THEN Aspen denies fail-closed without committing state or instantiating loose bytes.
