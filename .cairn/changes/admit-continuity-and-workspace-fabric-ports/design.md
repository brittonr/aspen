## Context

`docs/architecture.md` and `docs/distributed-system-fabric.md` establish Aspen's ownership law: pure `#![no_std]` primitives in `molten-core` and sibling kernel crates (`molten-preserves-core`, `molten-dataspace-core`, `molten-capability-authority-core`, `molten-retention-core`, `molten-service-fsm-core`) own deterministic validation, transition laws, bounds, and canonical identity inputs; `molten-node-host` owns capability-rooted local node state while excluding CLI, release policy, and workload semantics; adapters perform capability-rooted transport, storage, and telemetry effects; and optional system extensions own long-lived distributed-service protocols behind explicit manifest and fabric-port admission.

Five downstream consumers — `OnixResearch/onix-mesh`, `brittonr/tile`, `brittonr/rats`, `OnixResearch/rex-android`, and `OnixResearch/onix-darwin` — require shared personal Continuity state, content-addressed file/media drops, time-travel workspace snapshots, semantic lens queries, and biometric UCAN capability leases. Registering four explicit, optional, default-off system-extension fabric ports on Aspen allows all five consumers to share one authoritative distributed fabric without duplicating transport routers, peer trust stores, or retention engines, and without introducing any desktop, Wayland, or UI workload semantics into `molten-core` or `molten-node-host`.

## Decisions

### 1. Register four explicit, optional, default-off system-extension fabric ports over `IrohPeerMesh`

**Choice:** Admit four canonical `molten.fabric.port-descriptor.v1` entries in Aspen's fabric port registry (`crates/molten-core/src/fabric/socket/` and `crates/molten-transport-fabric/src/fabric/`), all defaulting to `enabled = false` and requiring explicit host-policy opt-in and system-extension manifest admission:

| Fabric Port ID | Fabric Port Class | Wire Substrate | Purpose |
| --- | --- | --- | --- |
| `onix.mesh.continuity.dataspace.v1` | `Transport` + dataspace boundary | `IrohPeerMesh` (`molten/mesh-pool/2`) | Replicated Synit/SAM Continuity & workspace assertions |
| `onix.mesh.drop.v1` | `Transport` + content-ref boundary | `IrohPeerMesh` (`molten/mesh-pool/2`) | Bounded Mesh Drop transfer envelopes referencing Mantle CAS (BLAKE3 + Bao) blobs |
| `onix.mesh.lease.v1` | `Authority` + `Transport` boundary | `IrohPeerMesh` (`molten/mesh-pool/2`) | Biometric/hardware-key UCAN lease requests, approvals, attenuations, and revocations |
| `onix.mesh.lens.v1` | `Transport` + query boundary | `IrohPeerMesh` (`molten/mesh-pool/2`) | Bounded Semantic Lens query/index assertion exchange |

Every frame crossing these four ports MUST carry canonical packed Preserves bytes (`molten-preserves-core::PackedValue`, strict canonical decode with explicit byte/depth/node ceilings, no annotations or trailing bytes) identified by domain-separated lowercase `blake3:` digests. Port resolution follows Aspen's existing fail-closed sequence (`molten.fabric.port-registry.v1` -> `molten.fabric.port-binding.v1`): unknown, duplicate, disabled, incompatible, over-authorizing, or stale-generation bindings deny before any listener or stream activation, with zero silent fallback.

**Rationale:** Reusing Aspen's canonical `fabric-port-descriptor-v1` registry and multiplexed `IrohPeerMesh` (`molten/mesh-pool/2`) prevents ad-hoc parallel Iroh routers while guaranteeing that hosts not opting into Continuity advertise zero extra surface area.

### 2. Workload-neutral Synit/SAM dataspace namespaces and lease-bound convergent retraction

**Choice:** Extend `molten-dataspace-core` and `remote-dataspace` admission rules with explicit workload-neutral namespace descriptors and lease-fenced assertion envelopes carrying canonical schema refs (`onix.mesh.aspen.assertion.v1`) for the four personal Continuity assertion families:
- `ClipboardAssertion`
- `ConvergenceAssertion`
- `WorkspaceContinuityAssertion`
- `LeaseRequestAssertion`

Aspen's `#![no_std]` kernels validate only structural invariants: namespace ownership, active service generation, lease-epoch fence, canonical `PackedValue` byte/depth/node bounds, declared schema-ref allowlist membership, and deterministic record-pattern matching. Aspen NEVER interprets clipboard MIME payloads, compositor window geometry, Wayland surfaces, terminal panes, or mobile UI state.

Every replicated assertion binds an owner session, monotonic generation, and finite lease horizon. When an owner disconnects, loses capability authority, rotates generation, or exceeds its lease horizon without renewal, `molten-dataspace-core` and the live/simulated transport shells execute deterministic lease-bound convergent retraction so every connected replica removes the stale assertion set and emits a canonical retraction boundary receipt.

**Rationale:** Keeping assertion schemas opaque beyond canonical Preserves shape and lease metadata preserves strict workload neutrality in `molten-core` and `molten-node-host` while giving all five ecosystem clients deterministic Synit/SAM cleanup semantics across partitions and device sleep/wake cycles.

### 3. Bind personal and workspace time-travel snapshots to `WorldCommit`, Prolly trees, and Mantle CAS GC roots

**Choice:** Map personal and workspace time-travel snapshots — including committed `onix.mesh.drop.v1` transfer roots and workspace continuity checkpoints — onto Aspen's existing `molten-world-commit-v1` (`WorldCommit`) and `molten-prolly-map` state roots governed by `molten-retention-core`:
- Snapshot payload blobs live in Mantle CAS referenced by typed, domain-separated lowercase `blake3:` (with Bao verified-streaming metadata in extension payloads) content references, never raw host paths or ambient store handles.
- `WorldCommit` capture fails closed if any referenced Mantle CAS blob or Prolly subtree node is missing from verified closure or if the mutable revision fence drifted during capture.
- `molten-retention-core` manages named retention holds for live personal/workspace snapshot roots and emits canonical GC-root registration and release receipts bridged by `molten-node-host` to host GC coordination (e.g., `onixos-gc.timer`). While any hold is active, host garbage collection MUST NOT reclaim the pinned Mantle CAS blob closure or Prolly snapshot pages; releasing a hold requires affirmative retention authority evidence before blobs become sweep-eligible.

**Rationale:** Anchoring time-travel history to `WorldCommit` + `molten-retention-core` eliminates duplicate snapshot databases across `onix-mesh`, `tile`, and `rats` and prevents silent data loss from asynchronous host garbage collection.

### 4. Bind biometric UCAN lease approval and mid-stream revocation to `molten-capability-authority-core` and `molten/observe/1`

**Choice:** Route all `onix.mesh.lease.v1` operations directly through `molten-capability-authority-core`:
- A `LeaseRequestAssertion` requests a bounded capability subset (explicit port IDs, namespace prefix, operation class, byte/rate limits, and absolute expiry).
- Approval requires verifiable hardware-key / biometric attestation evidence minted by an admitted signer (such as Aspen Vault, Android Keystore/StrongBox via `rex-android`, or Apple Secure Enclave via `onix-darwin`) bound to the exact request digest.
- `molten-capability-authority-core` validates strict non-escalating attenuation in `#![no_std]` pure code: delegated leases MUST NOT widen port scope, namespace scope, resource ceilings, or expiry beyond their parent delegation, and MUST fail closed on unknown caveats, expired bounds, or missing revocation refs.
- Revocation of a key, principal, delegation, or active lease emits a canonical revocation record propagated over `molten/observe/1`. Active `IrohPeerMesh` stream owners and `molten-dataspace-core` facets subscribed to `molten/observe/1` MUST enforce mid-stream termination and immediate assertion retraction upon observing a matching revocation, without waiting for lease expiry, emitting canonical revocation-enforcement receipts.

**Rationale:** Centralizing lease attenuation and revocation enforcement in `molten-capability-authority-core` and `molten/observe/1` guarantees uniform zero-trust enforcement across desktop, server, Android, and Apple peers.

### 5. Explicit non-goals and strict host-policy opt-in

**Choice:** Enforce at compile time, policy time, and test time that:
- Zero UI widgets, Wayland protocol definitions, compositor layout engines, clipboard decoders, or desktop/mobile workload crates or modules are added to `brittonr/aspen`.
- All four `onix.mesh.*` fabric ports ship default-off (`enabled = false`) in Aspen's default fabric port registry; enabling any port requires an explicit host policy manifest and an admitted system-extension descriptor referencing exact port versions, schemas, capabilities, and resource bounds.
- Nodes running with default host policy MUST NOT advertise the four ports on `molten/mesh-pool/2` and MUST reject any unsolicited frame targeting them before dataspace or extension delivery.

**Rationale:** Protecting Aspen's workload-neutral core ensures server-only, consensus-only, and headless cluster deployments incur zero policy, dependency, or attack-surface expansion from Continuity workloads.

### 6. Evidence granularity and live/simulation parity

**Choice:** Emit canonical Preserves receipts at trust, registration, binding, lease-grant/retraction, snapshot-capture/GC-root-hold, and revocation-enforcement boundaries, with bounded aggregate telemetry for stream throughput and drop transfers; never require standalone canonical receipts per individual clipboard frame or chunk packet. Every pure law MUST execute identically behind Aspen's live `IrohPeerMesh` adapter and deterministic simulation transport/time adapters (`fabric-simulation`).

## Functional core / imperative shell split

- **Pure core (`#![no_std]` + `alloc`):**
  - `molten-core/src/fabric/socket/`: port-descriptor registration, default-off resolution, exact-version matching, and workload-neutral non-claim enforcement for the four `onix.mesh.*` ports.
  - `molten-preserves-core`: canonical `PackedValue` encoding, strict bounded decoding, and domain-separated BLAKE3 digest derivation.
  - `molten-dataspace-core`: namespace policy checks, schema-ref allowlist checks, lease-epoch fencing, and deterministic convergent retraction transition laws.
  - `molten-retention-core` + `molten-core/src/worldcommit/`: `WorldCommit` typed-root closure checks, Prolly root binding, retention hold accounting, and GC-root pin/unpin eligibility decisions.
  - `molten-capability-authority-core`: biometric approval evidence verification inputs, non-escalating UCAN lease attenuation, revocation matching, and cleanup planning.
- **Imperative shell (`std` adapters and `molten-node-host`):**
  - `molten-transport-fabric` / `molten-fabric-transport`: `IrohPeerMesh` (`molten/mesh-pool/2`) ALPN/port multiplexing, bounded framed-envelope I/O, and live/simulation adapter parity.
  - `molten-node-host` / `molten-service-fsm-core`: host-policy opt-in loading, system-extension lifecycle supervision, capability-rooted local state persistence, and Mantle CAS GC-root hook coordination.
  - `fabric-observability` shell (`molten/observe/1`): live revocation broadcast/subscription fan-out and replay-complete trace capture hooks.

## Dependencies

- **Recorded Cairn graph dependencies (`metadata.json` `depends_on`):**
  - `distributed-system-fabric-boundary` (archived): workload-neutral fabric boundary and `molten.fabric.port-descriptor.v1` registry contract.
  - `fabric-transport-session-runtime` (archived): canonical fabric transport session, protocol registration, and live/simulation adapter contract.
  - `fabric-observability-integrity-runtime` (archived): canonical observability and read-only integrity observation contract.
  - `authority-identity-revocation` (archived): canonical authority contexts, delegation attenuation, and revocation cleanup rules.
  - `add-world-commit-replication-and-retention` (archived): `WorldCommit` replication, Prolly snapshot roots, and `molten-retention-core` retention holds.
  - `extract-no-std-dataspace-authority-and-protocol-kernels` (archived): `#![no_std]` `molten-dataspace-core`, `molten-capability-authority-core`, and `molten-preserves-core` kernel boundaries.
  - `adopt-self-improving-kiln-lattice-loop` (active): owns `workflows/molten-arena.ncl` tracking the prospective live transport/control-plane breakthroughs (`unify-live-fabric-control-and-data-plane`, `upgrade-multiplexed-iroh-mesh-transport`).
- **Prospective roadmap milestones (not yet active or archived Cairns on `origin/molten`):**
  - `unify-live-fabric-control-and-data-plane`, `upgrade-multiplexed-iroh-mesh-transport`, and `add-live-observability-and-time-travel-debugger` are tracked as future wire-cutover milestones for live `molten/mesh-pool/2` multiplexing and `molten/observe/1` time-travel replay; once authored as active Cairn changes on `molten`, they may be appended to `metadata.json` `depends_on` via `cairn change depend add`.

## Risks / Trade-offs

- **Dependency readiness:** Until `unify-live-fabric-control-and-data-plane`, `upgrade-multiplexed-iroh-mesh-transport`, and `add-live-observability-and-time-travel-debugger` are admitted on `molten`, live wire bindings for `molten/mesh-pool/2` and `molten/observe/1` remain gated behind those prerequisite changes; pure port descriptors, dataspace retraction laws, retention hold models, and attenuation checks can be specified and unit-tested deterministically ahead of live cutover.
- **Over-broad schema inspection risk:** Inspecting fields inside `ClipboardAssertion` or `WorkspaceContinuityAssertion` in `molten-core` would violate workload neutrality; mitigate by restricting kernel validation strictly to canonical Preserves envelope framing, namespace/schema refs, lease fences, and byte/depth bounds.
- **Stale GC-root pin leakage:** An uncleaned retention hold after device loss could pin Mantle CAS storage indefinitely; mitigate by binding retention holds to explicit TTL/epoch policies and operator-auditable hold-release receipts in `molten-retention-core`.
- **Revocation propagation lag during partitions:** A partitioned peer cannot receive a `molten/observe/1` revocation until connectivity resumes; mitigate by pairing `molten/observe/1` mid-stream push revocation with short finite lease TTLs enforced deterministically by `molten-capability-authority-core` and `molten-dataspace-core`.
