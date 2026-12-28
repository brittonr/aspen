## Why

Once `defragment-monolith-deps-and-build-rail` (C2), `upgrade-multiplexed-iroh-mesh-transport` (C1), and `unify-live-fabric-control-and-data-plane` (C3) establish vertical shell crates, a single Wasmtime 49 stack, pooled Iroh transport, and the unified live daemon, writing a real distributed workload on Aspen still faces three major gaps:

1. **No general Fabric effect world for Wasm components**: The default `molten.wasm.component.v1` profile (`wit/molten-component-runtime/runtime.wit`) is intentionally import-free and no-WASI; `molten.wasm.component.effects.v1` intentionally keeps `execution_admitted = false` as a contract-only `blob.get` definition (`docs/wasm-component-runtime.md:106-145`); and existing hosted actor/extension profiles remain scoped to `blob.get` only. Guests cannot access dataspace assertions, actor messaging, Prolly state, durable `iroh-blobs`, logical timers, or bounded telemetry.
2. **No Guest SDK (763 LOC to write a callback)**: Aspen ships no guest SDK crate and no unified build command delegating to Mantle. To fit inside fixed no-WASI memory and the legacy 100,000-fuel cap, `examples/component-extension/` had to write **763 LOC of zero-dependency `#![no_std]` Rust** hand-rolling a 256 KiB bitmap `GlobalAlloc`, `cabi_realloc`, a SWAR-optimized packed Preserves codec, and BLAKE3 from scratch.
3. **No Wasmtime 49 Typed Component RPC after Wasmtime 33 Pilot Retirement**: C2 cleanly retired the Wasmtime 33 hello-world wRPC pilot; real distributed components need a new versioned Wasmtime 49 typed WIT RPC profile over `IrohPeerMesh` (`molten/mesh-pool/2`) carrying forward every transferred Mantle, Preserves/wire identity, authority, uncertainty, and replay invariant.

## What Changes

- **Separately Admitted Fabric WIT World (`molten.wasm.component.fabric.v1` / `aspen:fabric@1.0.0`)**: Leave the import-free default (`molten.wasm.component.v1`), the contract-only `molten.wasm.component.effects.v1` (`execution_admitted = false`), and prior hosted profiles untouched. Add a new separately admitted, closed, no-WASI Mantle world `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`) exposing six bounded, deterministic-replay-logged capability interfaces: `dataspace`, `actor`, `state`, `blob`, `time`, and `telemetry`. Wrap every effectful host future in an independently operated deadline and cancellation owner (in addition to finite guest fuel, epoch interruption, and cumulative memory/byte/call budgets), persist reservation and terminal/uncertain outcome before replay, and poison the guest session on post-reservation host failure.
- **Official `#![no_std]` `aspen-sdk` Guest Crate & Mantle-Built Bundle Flow**: Add `crates/aspen-sdk` and `crates/aspen-sdk-macros` (explicitly listed in `[workspace] members`, Octet `default_scope`, `[profile.release.package]`, `moltenOwnedCrates`, and `license-policy.tsv`, since the `crates/molten-*` glob does not auto-enroll `aspen-*`) sharing `molten-preserves-core` directly. Build guest components strictly through the pinned **`OnixResearch/mantle`** producer (never adding an Aspen `wasm32-unknown-unknown` cross-build exception), exposing the `dev build` library workflow and verified Mantle bundle readback handed off to `streamline-progressive-authority-and-cli-ux` (C5).
- **New Versioned Wasmtime 49 Typed WIT RPC Profile (`molten-fabric-wit-rpc-v1`)**: Introduce `molten-fabric-wit-rpc-v1` (ALPN `molten/fabric-wit-rpc/1`) over Aspen's single Wasmtime 49 runtime and `IrohPeerMesh`, carrying forward every transferred obligation from C2's retired `component-rpc-pilot` spec (Mantle materialization, dual WIT-wire + canonical Preserves identity retention, admitted transport, full Basalt/UCAN authority, declared unary call shapes denying undeclared streams/futures, replayable transcripts, diagnostic-only telemetry, pure functional core, and explicit non-claims).
- **Cross-Repo Rising-Tide Upstream Fixes**: Add single-step Rust-guest → verified Mantle component bundle packaging (`mantle build-bundle`) upstream in `OnixResearch/mantle`, and fix any Wasmtime 49 hostcall checkpointing / typed-RPC linker gap upstream in the single `hardened-wasmtime` repository (`https://seed.radicle.garden/z3hRCegTsS8jpJVgxYfb9psEzxHpG.git`, which provides both `hardened-wasmtime-runtime` and `hardened-wasmtime-shell`).

## Success Criteria

- **SC-01**: A `<50 LOC` `aspen-sdk` stateful actor compiles strictly through pinned `OnixResearch/mantle` (driven by the `dev build` workflow with verified bundle readback), executes all 6 `aspen:fabric@1.0.0` interfaces under explicit UCAN grants, and replays bit-identically offline with zero live adapters while leaving `molten.wasm.component.v1` and `molten.wasm.component.effects.v1` (`execution_admitted = false`) untouched.
- **SC-02**: Every effectful host future is governed by an independently operated deadline/cancellation owner plus guest fuel, epoch, and cumulative memory/byte/call ceilings; tests pass for a never-ready host future, lost result after submission (`Uncertain` + session poison), ungranted hostcalls, ambient WASI imports, and stale generation/incarnation fences.
- **SC-03**: `molten-fabric-wit-rpc-v1` invokes arbitrary admitted component methods concurrently across distinct nodes on Wasmtime 49 + `IrohPeerMesh`, retaining both WIT-wire and canonical Preserves identities and denying loose artifacts, undeclared streams/futures, wrong methods, and revoked grants fail-closed.
- **SC-04**: `crates/aspen-sdk` and `crates/aspen-sdk-macros` are explicitly registered in `Cargo.toml`, `flake.nix`, Octet `default_scope`, and `license-policy.tsv`, passing `checks.nextest` and `checks.octet-workspace` with zero findings.

## Out of Scope

- Enabling ambient WASI filesystem, sockets, clocks, or environment variables for guest components, or adding local `wasm32-unknown-unknown` cross-builds to Aspen (`AGENTS.md`).
- Modifying the contract-only `molten.wasm.component.effects.v1` (`execution_admitted = false`) or mutating `molten.wasm.component.v1`.
- Multi-host physical chaos failover qualification (owned by `qualify-golden-multihost-fabric-proof`).

## Capabilities

### Added Capabilities
- `wasm-component-runtime`: Separately admitted `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`) Mantle world with independently bounded async host futures, exact offline replay, and explicitly registered `#![no_std]` `crates/aspen-sdk` + `crates/aspen-sdk-macros`.
- `system-extension-runtime`: Hosted Wasmtime 49 execution of `molten.wasm.component.fabric.v1` actors and system extensions backed by `crates/molten-runtime-shell`.
- `component-rpc-pilot`: New versioned Wasmtime 49 typed WIT RPC profile (`molten-fabric-wit-rpc-v1`, ALPN `molten/fabric-wit-rpc/1`) satisfying every transferred invariant from the retired Wasmtime 33 pilot.

## Impact

- **Files (Post-C2 Vertical Crate Paths)**:
  - `wit/aspen-fabric/` (`aspen:fabric@1.0.0` WIT world), `config/wasm-component-runtime/` (Nickel contracts & measured fuel/memory/call profiles for `molten.wasm.component.fabric.v1`)
  - `crates/aspen-sdk/` and `crates/aspen-sdk-macros/` (new workspace crates explicitly listed in `Cargo.toml`, `flake.nix`, Octet `default_scope`, `license-policy.tsv`)
  - `crates/molten-wasm-policy-core/src/` (pure capability-matrix, cumulative budget, fence, and session-poisoning laws for `molten.wasm.component.fabric.v1` and `molten-fabric-wit-rpc-v1`)
  - `crates/molten-runtime-shell/src/{wasm,extension}/` and `crates/molten-cli/src/` (Wasmtime 49 Fabric hostcall adapter with explicit deadline/cancellation owner, replay persistence, typed WIT RPC router, `dev build` Mantle bridge)
  - `examples/aspen-actor-sdk/` (`<50 LOC` reference actor)
  - `docs/wasm-component-runtime.md`, `docs/system-extension-runtime.md`, `docs/component-rpc-pilot.md`
- **Upstream Rising-Tide Repos (Exact Consumed Sources)**:
  - `OnixResearch/mantle` (`https://github.com/OnixResearch/mantle.git`: guest build + WAC composition + verified Mantle materialization bundle producer for `dev build`)
  - `hardened-wasmtime` (`https://seed.radicle.garden/z3hRCegTsS8jpJVgxYfb9psEzxHpG.git`: single repo for `hardened-wasmtime-runtime` & `hardened-wasmtime-shell` Wasmtime 49 hostcall checkpointing and typed WIT RPC linker hooks)
- **Testing**: Pure-core policy/budget tests, Hegel differential codec tests (`aspen-sdk` ↔ `molten-preserves-core`), Mantle-built compiled-guest end-to-end tests across all 6 interfaces, never-ready-future + lost-result-after-submission + zero-live-adapter offline replay + first-divergence tests, cross-node concurrent `molten-fabric-wit-rpc-v1` positive/negative tests, `checks.nextest`, Octet zero-finding gate, `checks.molten-wasm-policy-core-no-std`, `nix run .#cairn-validate-strict`, and `nix flake check`.
- **Non-Claims**: Wasmtime 49 sandboxed execution and bounded hostcalls do not prove guest business-logic correctness, hardware side-channel immunity, or multi-host production qualification.
