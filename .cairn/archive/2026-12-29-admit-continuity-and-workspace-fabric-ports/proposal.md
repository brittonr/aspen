## Why

Personal Continuity, workspace synchronization, peer-to-peer content drops, semantic lens queries, and hardware-backed biometric lease brokering span five ecosystem repositories: `OnixResearch/onix-mesh`, `brittonr/tile`, `brittonr/rats`, `OnixResearch/rex-android`, and `OnixResearch/onix-darwin`. Without explicit optional fabric ports registered on `brittonr/aspen`, those clients would either duplicate parallel Iroh routers, peer trust maps, and ad-hoc JSON daemons or attempt to push desktop and mobile workload logic into `molten-core` and `molten-node-host`.

Per `docs/architecture.md` and `docs/distributed-system-fabric.md`, Aspen MUST remain a strictly workload-neutral, policy-gated distributed-systems fabric where canonical Preserves bytes identified by BLAKE3 define boundary identity, optional system extensions own domain protocols behind explicit manifest and fabric-port admission, and applications consume admitted services without inheriting adapter or node-core authority. Registering four optional, default-off Continuity and Workspace fabric ports makes Aspen the single authoritative distributed fabric for all five consumers while preserving zero UI, Wayland, or desktop workload coupling inside Aspen.

## What Changes

- Register four explicit, optional, default-off system-extension fabric ports in Aspen's fabric port registry (`molten.fabric.port-descriptor.v1`, `molten.fabric.port-registry.v1`, `molten.fabric.port-binding.v1`) multiplexed over `IrohPeerMesh` (`molten/mesh-pool/2`) and carrying canonical packed Preserves values (`molten-preserves-core` `PackedValue`) identified by domain-separated BLAKE3 digests:
  - `onix.mesh.continuity.dataspace.v1` — distributed Synit/SAM dataspace replication for personal Continuity and workspace state assertions.
  - `onix.mesh.drop.v1` — content-addressed peer transfer framing referencing Mantle CAS (BLAKE3 + Bao) blobs.
  - `onix.mesh.lease.v1` — biometric/hardware-key UCAN lease request, approval, attenuation, and revocation brokering.
  - `onix.mesh.lens.v1` — bounded Semantic Lens query and index assertion exchange.
- Specify workload-neutral distributed Synit/SAM dataspace namespaces (`molten-dataspace-core`) and lease-bound convergent retraction policies for personal Continuity assertions (`ClipboardAssertion`, `ConvergenceAssertion`, `WorkspaceContinuityAssertion`, `LeaseRequestAssertion`) identified by canonical schema refs (`onix.mesh.aspen.assertion.v1`), so `onix-mesh`, `tile`, `rats`, `rex-android`, and `onix-darwin` share one fabric without leaking UI, compositor, or desktop semantics into `molten-core` or `molten-node-host`.
- Bind personal and workspace time-travel snapshots (including `onix.mesh.drop.v1` committed transfer roots) to Aspen `WorldCommit` (`molten-world-commit-v1`) and Prolly snapshot retention (`molten-retention-core` + `molten-prolly-map`) with typed Mantle CAS blob references and explicit GC-root coordination so host garbage collectors cannot reclaim live pinned snapshot closures.
- Bind biometric UCAN lease approval and non-escalating attenuation (`onix.mesh.lease.v1`) directly to `molten-capability-authority-core` with deterministic mid-stream revocation propagation over `molten/observe/1` that halts active sessions and retracts affected dataspace assertions immediately.
- Enforce explicit non-goals: zero UI widgets, Wayland protocols, compositor layouts, or desktop/mobile workload logic in `brittonr/aspen`; all four ports remain optional, manifest-admitted, and default-off unless explicitly enabled in host policy.

## Capabilities

### New Capabilities

- `fabric-transport.continuity-workspace-ports`: four optional, default-off system-extension fabric ports (`onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, `onix.mesh.lens.v1`) carrying canonical packed Preserves + BLAKE3 over `IrohPeerMesh` (`molten/mesh-pool/2`).
- `remote-dataspace.continuity-namespaces`: workload-neutral Synit/SAM dataspace namespace isolation and lease-bound convergent retraction for `ClipboardAssertion`, `ConvergenceAssertion`, `WorkspaceContinuityAssertion`, and `LeaseRequestAssertion`.
- `world-commit.continuity-snapshot-retention`: `WorldCommit` / Prolly snapshot retention (`molten-retention-core`) with Mantle CAS (BLAKE3 + Bao) blob references and explicit GC-root coordination.
- `authority.biometric-ucan-leases`: `molten-capability-authority-core` biometric UCAN lease approval, non-escalating attenuation, and mid-stream revocation propagation over `molten/observe/1`.

### Modified Capabilities

- None. Existing fabric ports, default registries, ALPN tables, and core node policies remain unchanged unless a host explicitly opts into the new system-extension ports.

## Out of Scope

- Any UI widgets, Wayland/compositor protocols, window layout logic, clipboard format renderers, or mobile/desktop application logic inside `brittonr/aspen`.
- Default-on activation or silent fallback of any `onix.mesh.*` port on nodes whose host policy does not explicitly admit them.
- Implementing the downstream `onix-mesh` system extension crate, `tile` compositor integration, `rats` terminal integration, `rex-android` Android client, or `onix-darwin` Apple client (owned by their respective repositories).
- Relaxing `molten-core` `#![no_std]` determinism, `molten-node-host` workload neutrality, or fail-closed fabric port resolution.

## Impact

- **Crates**: `crates/molten-core/src/fabric/socket/`, `crates/molten-core/src/fabric_transport/`, `crates/molten-transport-fabric/`, `crates/molten-fabric-transport/`, `crates/molten-dataspace-core/`, `crates/molten-preserves-core/`, `crates/molten-retention-core/`, `crates/molten-prolly-map/`, `crates/molten-world-snapshot/`, `crates/molten-capability-authority-core/`, `crates/molten-node-host/`, and `crates/molten-service-fsm-core/`.
- **Specs**: `.cairn/specs/fabric-transport/spec.md`, `.cairn/specs/remote-dataspace/spec.md`, `.cairn/specs/world-commit/spec.md`, and `.cairn/specs/authority-identity-revocation/spec.md`.
- **Downstream consumers**: `OnixResearch/onix-mesh` (`admit-onix-mesh-aspen-system-extension`), `brittonr/tile`, `brittonr/rats`, `OnixResearch/rex-android`, and `OnixResearch/onix-darwin`.
- **Verification**: pure `#![no_std]` port-descriptor and attenuation tests, deterministic simulation + live parity fixtures, default-off negative admission tests, convergent retraction partition/disconnect tests, Mantle CAS closure and GC-root hold tests, and mid-stream `molten/observe/1` revocation tests.
