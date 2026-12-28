## Context

Following C2 (`defragment-monolith-deps-and-build-rail`), C1 (`upgrade-multiplexed-iroh-mesh-transport`), and C3 (`unify-live-fabric-control-and-data-plane`), Aspen has a single Wasmtime 49 runtime, retired Wasmtime 33 pilot, pooled Iroh mesh, durable `iroh-blobs`, live federated dataspace, and cluster actor router. This design introduces a separately admitted Fabric WIT world, an official `#![no_std]` `aspen-sdk` built exclusively through pinned Mantle, and a new versioned Wasmtime 49 typed WIT RPC profile while preserving every existing Wasm profile untouched.

## Decisions

### Decision 1: Separately Admitted `molten.wasm.component.fabric.v1` World with Independent Host-Future Cancellation Owner

**Choice:** Preserve `molten.wasm.component.v1` (import-free default), `molten.wasm.component.effects.v1` (`execution_admitted = false` contract-only spec), and prior hosted profiles untouched. Register a new separately admitted Mantle world `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`, closed, zero WASI) exposing `dataspace`, `actor`, `state`, `blob`, `time`, and `telemetry`. Enforce four independent safety layers on every hostcall:
1. **Pure Policy Admission (`molten-wasm-policy-core`)**: Fresh Basalt/UCAN grant check, exact `(generation, incarnation)`, monotone `sequence`, and cumulative per-turn/per-instance memory, byte, call-count, and fuel budgets.
2. **Independent Host-Future Deadline & Cancellation Owner**: Because Wasmtime epoch interruption alone does NOT cancel a blocked or never-ready host I/O future, every effectful hostcall future is wrapped in an explicit host-side `tokio::select!` deadline + cancellation watch owner (with separate finite cleanup budget) that cancels unresponsive host I/O deterministically independently of Wasm epoch ticks.
3. **Reservation-Before-Effect & Durable Outcome-Before-Replay**: Persist canonical request reservation before invoking any shell port; persist terminal or `Uncertain` outcome before returning to the guest or admitting offline replay. Any post-reservation host failure or lost result poisons the guest session and yields `Uncertain` without silent retry.
4. **Zero-Adapter Offline Replay**: Offline replay constructs the guest with zero live effect ports and zero authority grants, feeding only the persisted effect log and stopping at the first carrier/sequence/output divergence.

**Rationale:** Resolves the host-blocking loophole of epoch-only interruption, avoids breaking existing intentionally-inactive contracts (`docs/wasm-component-runtime.md:106-145`), and preserves exact offline determinism.

### Decision 2: Official `#![no_std]` `aspen-sdk` Built Strictly via Pinned Mantle (No Aspen Cross-Build)

**Choice:** Add `crates/aspen-sdk` (`#![no_std]` + `alloc`, sharing `molten-preserves-core` directly for canonical packed Preserves and BLAKE3) and `crates/aspen-sdk-macros` (`#[aspen::actor]`, `#[aspen::service]`), explicitly listed in `Cargo.toml`'s `[workspace] members` (since `crates/molten-*` glob does not match `aspen-*`), `[workspace.metadata.octet] default_scope`, `[profile.release.package]`, `flake.nix` `moltenOwnedCrates`, and `license-policy.tsv`. Following `AGENTS.md` ("do not add `wasm32-unknown-unknown` cross-builds"), Aspen does NOT compile Wasm guests itself: guest compilation, WAC composition, and verified materialization bundle generation live in the pinned **`OnixResearch/mantle`** producer, invoked through a library bridge in `crates/molten-runtime-shell` and exposed on the CLI as **`dev build`** (handed off cleanly to `streamline-progressive-authority-and-cli-ux`, C5, with verified bundle readback and end-to-end test).

**Rationale:** Shares one canonical Preserves implementation across host and guest, cuts guest boilerplate from 763 LOC to <50 LOC, respects `AGENTS.md`'s no-cross-build boundary, and ensures `dev build` has an explicit owner across C4 and C5.

### Decision 3: New Versioned Wasmtime 49 Typed WIT RPC Profile (`molten-fabric-wit-rpc-v1`) on Dedicated ALPN Pool Entry

**Choice:** Implement `molten-fabric-wit-rpc-v1` directly on `hardened-wasmtime-runtime` (Wasmtime 49), registering its protocol handler onto C3's shared `iroh::protocol::Router` when C4 lands over a **distinct pooled QUIC connection entry in `IrohPeerMesh` negotiated specifically with ALPN `molten/fabric-wit-rpc/1`** (keyed by `(EndpointId, Alpn = "molten/fabric-wit-rpc/1", Generation)`—never multiplexing two QUIC ALPNs onto one `molten/mesh-pool/2` connection, since QUIC negotiates ALPN per connection). Prefix each remote stream with an explicit versioned byte-level discriminator (`b"MWR1"` + canonical header) so a peer admitted only for `molten/mesh-pool/2` cannot dispatch `molten/fabric-wit-rpc/1` and vice versa. Clean-room adapt the **`n0-computer/irpc`** local-vs-remote typed channel unification pattern (`Local` in-process typed channel vs `Remote` pooled QUIC stream behind one typed RPC client surface) directly over Aspen's canonical wire framing—explicitly **excluding** `irpc`'s `postcard` serialization and 0-RTT stream mode so every RPC call preserves canonical packed Preserves + WIT wire-value dual identity and authenticated 1-RTT handshake admission. Local in-process typed RPC calls MUST undergo the exact same pre-effect admission, caller/callee component ref, Basalt/UCAN authority, resource/delivery/retry-dedup, and replayable transcript checks as remote calls, recording **truthful local transport provenance** rather than fabricating a QUIC session. Satisfy every transferred requirement from C2's retired `component-rpc-pilot` spec explicitly: Mantle-materialized client/server bundles, dual retention of WIT wire-value digests and canonical packed Preserves request/result refs, admitted transport isolation, full admission binding peer/session, operation identity, **caller AND callee component refs**, interface/method scope, policy, Basalt/UCAN authority, **resources**, **delivery**, **retry/dedup**, and replay context, explicitly declared unary call shapes denying undeclared WIT streams/futures/implicit cancellation fail-closed, canonical replayable transcripts binding all of those identities (including `resource`, `delivery`, and `retry/dedup`), diagnostic-only redacted telemetry, pure functional core planning, and explicit non-claims.

**Rationale:** Replaces the retired Wasmtime 33 hello-world stub cleanly on the single workspace Wasmtime 49 stack with zero spec contradiction.

## Cross-Repo Rising-Tide Boundaries

- **`OnixResearch/mantle`** (`https://github.com/OnixResearch/mantle.git`): Spawn a dedicated worker (narrow Kiln claim) to add single-step Rust-guest → verified Mantle materialization bundle packaging (`mantle build-bundle` + Rust API) with regression tests merged to `main`, then consume that exact pinned revision from Aspen's `dev build` workflow.
- **`hardened-wasmtime`** (`https://seed.radicle.garden/z3hRCegTsS8jpJVgxYfb9psEzxHpG.git`): Single upstream repository providing both `hardened-wasmtime-runtime` and `hardened-wasmtime-shell`; fix any Wasmtime 49 hostcall checkpointing or typed WIT RPC linker gap upstream with regression tests rather than bypassing the hardened wrapper locally.

## Risks and Mitigations

- **Never-ready host future hanging an executor thread**: *Mitigation*: Every effectful hostcall runs under an independently operated async deadline + cancellation owner, explicitly verified by a never-ready future test that aborts within deadline and classifies as `Uncertain` if submitted.
- **Fuel exhaustion inside `aspen-sdk` Preserves encoding**: *Mitigation*: Measure `molten-preserves-core` inside Wasmtime 49 and publish explicit reviewed fuel profiles (`micro-callback`, `actor-turn`, `service-handler`) in `config/wasm-component-runtime/`.
- **Workspace check omission for `aspen-*` crates**: *Mitigation*: Explicitly enroll `crates/aspen-sdk` and `crates/aspen-sdk-macros` in `[workspace] members`, Octet `default_scope`, `[profile.release.package]`, `moltenOwnedCrates`, and `license-policy.tsv`, verified by `checks.nextest`, `checks.octet-workspace`, and `checks.license-boundary`.

## Testing and Verification Strategy

- **Pure-core (`molten-wasm-policy-core`, `molten-preserves-core`, `aspen-sdk`)**: Capability matrix grant/denial tests, cumulative memory/byte/call/fuel ceiling tests, monotone sequence & fence checks, and Hegel differential codec tests (`aspen-sdk` ↔ host `molten-preserves-core`).
- **Mantle-Built Compiled Guest & Host Future Fault Suites**:
  - Build `<50 LOC` `examples/aspen-actor-sdk/` via pinned Mantle (`dev build` + verified bundle readback), execute all 6 `aspen:fabric@1.0.0` interfaces live, then replay offline from persisted effect log with zero live adapters and zero authority grants;
  - Planted negative controls: tampered hostcall log → immediate `first_divergence`; never-ready host future → bounded cancellation within deadline; lost result after submission → session poison + `Uncertain` without retry; ungranted hostcall → pre-effect denial; ambient WASI import → instantiation denial; non-canonical guest output → decode denial; `molten.wasm.component.effects.v1` still `execution_admitted = false`;
  - Cross-node concurrent `molten-fabric-wit-rpc-v1` positive + negative controls (loose artifact, undeclared stream/future, unadmitted method, revoked grant, reordered transcript).
- **Static & Policy Gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, workspace & library Octet zero-finding gates (covering `aspen-sdk` & `aspen-sdk-macros`), `checks.molten-wasm-policy-core-no-std`, `checks.license-boundary`, `nix run .#cairn-validate-strict`, and `nix flake check`.

## Claim and Non-Claim Boundaries

- **Claims**: Separately admitted `molten.wasm.component.fabric.v1` execution with independent host-future cancellation ownership and zero-adapter offline replay, explicitly registered `#![no_std]` `aspen-sdk` built via pinned Mantle, and Wasmtime 49 `molten-fabric-wit-rpc-v1` typed RPC.
- **Non-Claims**: Does not expose ambient WASI, does not add Aspen-local Wasm cross-builds, does not prove hardware side-channel immunity, and does not establish multi-host production qualification.
