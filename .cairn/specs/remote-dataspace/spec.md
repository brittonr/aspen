# Remote Dataspace Specification

## Purpose

Defines the `remote-dataspace` capability.

## Requirements

### Requirement: Capability-authenticated local source
r[molten.remote_dataspace.recorded_session_source] Molten MUST bind a local recorded session to capabilities for both initialized node identities, a topic, and a receiver-allocated monotonic generation. It MUST atomically persist bounded ordered canonical observations and their predecessor hashes. A sender MUST derive introductions only from the exact current open generation's committed history and established identity/session bootstrap, never from caller-carried reference lists or snapshots.

#### Scenario: Positive committed introduction
- GIVEN the receiver commits an assertion naming a reference
- WHEN the same generation builds a message carrying that reference
- THEN the message can be built without granting delivery authority.

#### Scenario: Retraction and close
- GIVEN a live introducing assertion
- WHEN its last occurrence retracts or its generation closes
- THEN later builds carrying the reference refuse before envelope publication.

#### Scenario: Currentness and corruption
- GIVEN a stale generation, mismatched peer/topic, gap, or changed predecessor hash
- WHEN the sender builds
- THEN no envelope is returned and canonical denial evidence identifies the refusal.

#### Scenario: Retraction after build
- GIVEN a referenced message was built while its introduction was live
- WHEN the introducing assertion retracts before local publication
- THEN publication rechecks the exact source and refuses before writing the envelope.

#### Scenario: Metadata is not an introduction
- GIVEN a protocol message carries protocol/schema/evidence metadata and an application body reference
- WHEN only its metadata has appeared in earlier traffic
- THEN the application body reference remains unknown; metadata never becomes a transferred capability or establishes knowledge of it.

#### Scenario: Capacity preserves close
- GIVEN a valid live recording reaches its nonterminal observation or byte bound
- WHEN a normal operation and then close are requested
- THEN the normal operation refuses without mutation and the reserved terminal capacity permits close and monotonic readmission.

#### Scenario: Local evidence is not a live acknowledgment
- GIVEN a referenced envelope and only a local/recorded source profile
- WHEN an unbound live gossip publication is requested
- THEN it refuses rather than treating the local recording as authenticated network-receiver knowledge.

### Requirement: Distributed Synit/SAM dataspace namespaces isolate Continuity and workspace assertions without workload leakage
r[molten.remote_dataspace.continuity_namespaces] Aspen MUST support explicit, workload-neutral distributed Synit/SAM dataspace namespaces in `molten-dataspace-core` for personal Continuity and workspace assertions replicated over `onix.mesh.continuity.dataspace.v1` and queried over `onix.mesh.lens.v1`. Namespace admission MUST bind an explicit namespace identifier, owning system extension, active service generation, admitted capability scope, and canonical Preserves schema ref allowlist (`onix.mesh.aspen.assertion.v1`) covering `ClipboardAssertion`, `ConvergenceAssertion`, `WorkspaceContinuityAssertion`, and `LeaseRequestAssertion` records. `molten-dataspace-core` and `molten-node-host` MUST enforce namespace isolation, record-pattern matching bounds, and canonical packed Preserves shape ceilings without interpreting desktop, clipboard, compositor, or mobile UI semantics.

#### Scenario: Admitted Continuity assertions replicate across heterogeneous ecosystem peers
- GIVEN two or more authorized peers (spanning `onix-mesh`, `tile`, `rats`, `rex-android`, or `onix-darwin`) bound to the same Continuity dataspace namespace over `onix.mesh.continuity.dataspace.v1`
- WHEN a peer publishes a canonical packed Preserves `ClipboardAssertion`, `ConvergenceAssertion`, `WorkspaceContinuityAssertion`, or `LeaseRequestAssertion` within namespace and schema-ref bounds
- THEN `molten-dataspace-core` admits the assertion by its canonical BLAKE3 digest and namespace/generation fence
- AND delivers matching observe notifications to subscribed peers without inspecting UI-specific fields.

#### Scenario: Cross-namespace or undeclared schema assertion denies fail-closed
- GIVEN an active peer session authorized only for one Continuity namespace and the declared `onix.mesh.aspen.assertion.v1` schema set
- WHEN the peer attempts to assert into an unauthorized namespace or publishes an undeclared schema ref
- THEN `molten-dataspace-core` denies the assertion before turn commit
- AND emits canonical denial evidence without mutating dataspace state.

### Requirement: Replicated Continuity assertions obey lease-bound convergent retraction
r[molten.remote_dataspace.lease_bound_convergent_retraction] Every replicated personal Continuity or workspace assertion (`ClipboardAssertion`, `ConvergenceAssertion`, `WorkspaceContinuityAssertion`, `LeaseRequestAssertion`) MUST bind an owner session identity, monotonic service generation, and finite lease epoch. When the asserting owner disconnects, rotates generation, loses capability authority, or allows its lease horizon to expire without an admitted renewal, Aspen MUST deterministically retract the owner's lease-bound assertions across participating replicas so all connected views converge to the retracted state and emit canonical retraction boundary receipts.

#### Scenario: Owner disconnect or lease expiry triggers deterministic convergent retraction
- GIVEN a peer that published a `ClipboardAssertion` and `WorkspaceContinuityAssertion` under an active lease epoch on `onix.mesh.continuity.dataspace.v1`
- WHEN the peer disconnects or its lease horizon expires in live execution or deterministic simulation
- THEN participating replicas deterministically retract every assertion bound to that expired session and lease epoch
- AND subscribed observers receive matching retraction events so all replicas converge to identical dataspace state hashes.

#### Scenario: Stale generation re-assertion after retraction is rejected
- GIVEN a peer whose assertions were retracted after a generation rotation or lease expiry
- WHEN a delayed frame carrying the superseded generation or expired lease epoch arrives over `molten/mesh-pool/2`
- THEN `molten-dataspace-core` rejects the stale assertion without reinstating it
- AND records a canonical stale-generation denial receipt.
