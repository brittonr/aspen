## ADDED Requirements

### Requirement: Continuity and workspace system-extension fabric ports register fail-closed
r[molten.fabric_transport.continuity_workspace_port_registry] Aspen MUST register four explicit, optional system-extension fabric ports in its canonical fabric port registry (`molten.fabric.port-descriptor.v1`, `molten.fabric.port-registry.v1`, `molten.fabric.port-binding.v1`): `onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, and `onix.mesh.lens.v1`. Each port descriptor MUST bind exact version, mechanism class, canonical input and output schema refs, required authority and resource classes, determinism and replay classes, explicit non-claims, and default-off enablement (`enabled = false`). Frames traversing these four ports MUST carry canonical packed Preserves values (`molten-preserves-core::PackedValue`, without annotations or trailing bytes) identified by domain-separated lowercase BLAKE3 digests over multiplexed `IrohPeerMesh` (`molten/mesh-pool/2`). Port resolution MUST reject unknown, duplicate, disabled, incompatible, stale-generation, or over-authorizing bindings with zero silent fallback.

#### Scenario: Explicitly admitted Continuity port resolves and binds over IrohPeerMesh
- GIVEN a host policy that explicitly enables `onix.mesh.continuity.dataspace.v1` and an admitted system-extension manifest matching the exact descriptor version, schema refs, authority grants, and resource bounds
- WHEN fabric port resolution runs during system-extension activation
- THEN Aspen emits a canonical `molten.fabric.port-binding.v1` receipt binding the exact port descriptor to the active service generation
- AND routes framed canonical packed Preserves messages over `IrohPeerMesh` (`molten/mesh-pool/2`) after verifying strict canonical encoding and BLAKE3 digest identity.

#### Scenario: Noncanonical or oversized Preserves frame denies before delivery
- GIVEN an active `onix.mesh.drop.v1` or `onix.mesh.lens.v1` stream over `molten/mesh-pool/2`
- WHEN a remote peer sends a frame carrying annotated Preserves bytes, trailing bytes, non-minimal encodings, or a payload exceeding the descriptor's admitted byte, depth, or node ceiling
- THEN `molten-preserves-core` rejects the frame during strict preflight decoding
- AND Aspen emits canonical denial evidence without delivering the frame to the extension or dataspace.

#### Scenario: Version mismatch or duplicate registration denies without fallback
- GIVEN a system-extension manifest requesting `onix.mesh.lease.v2` or attempting to bind `onix.mesh.lease.v1` while another active generation owns it
- WHEN port resolution evaluates the registry
- THEN resolution denies the binding fail-closed
- AND leaves existing active port registrations and `molten/mesh-pool/2` routes unchanged.

### Requirement: Continuity and workspace ports preserve strict workload neutrality and default-off posture
r[molten.fabric_transport.continuity_workspace_workload_neutrality] Aspen MUST keep `molten-core`, `molten-node-host`, and transport adapters strictly workload-neutral when admitting `onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, and `onix.mesh.lens.v1`. Aspen MUST NOT include UI widgets, Wayland protocol definitions, compositor layout engines, or desktop/mobile workload logic in any workspace crate. All four ports MUST remain disabled by default unless explicitly configured in host policy and bound to an admitted system-extension manifest, and a default-off node MUST NOT advertise them or accept unsolicited frames targeting them.

#### Scenario: Default host policy advertises no Continuity or workspace ports
- GIVEN a node starting with default host policy that does not enable any `onix.mesh.*` fabric port
- WHEN `molten-node-host` initializes the fabric port registry and `IrohPeerMesh` listener
- THEN none of `onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, or `onix.mesh.lens.v1` is bound or advertised
- AND any unsolicited inbound frame targeting those port identifiers is denied before extension or dataspace dispatch.

#### Scenario: Core crates remain free of desktop or UI workload semantics
- GIVEN the `#![no_std]` kernel crates (`molten-core`, `molten-dataspace-core`, `molten-capability-authority-core`, `molten-retention-core`) and `molten-node-host`
- WHEN port admission, framing, and transport routing run in live or deterministic simulation mode
- THEN all decisions depend solely on canonical port descriptors, schema refs, authority contexts, resource bounds, and BLAKE3 identities
- AND no UI, Wayland, compositor, or application-specific payload interpretation occurs inside Aspen.
