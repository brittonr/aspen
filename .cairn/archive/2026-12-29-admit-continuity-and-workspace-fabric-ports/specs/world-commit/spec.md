## ADDED Requirements

### Requirement: Personal and workspace time-travel snapshots bind to WorldCommit and Prolly retention roots
r[molten.world_commit.continuity_snapshot_retention] Aspen MUST allow admitted Continuity and workspace system extensions (including committed `onix.mesh.drop.v1` transfer roots and workspace state checkpoints) to bind time-travel snapshots to canonical `WorldCommit` (`molten-world-commit-v1`) records and `molten-prolly-map` state roots governed by `molten-retention-core`. Every snapshot root MUST reference payload blobs exclusively via typed, domain-separated lowercase `blake3:` Mantle CAS content references rather than ambient filesystem paths. Snapshot capture MUST fail closed if any referenced Mantle CAS blob or Prolly subtree node is missing from verified closure or if the mutable revision fence drifted before publication, and restore planning MUST remain pure and re-verify current authority and schema admission before effects.

#### Scenario: Complete personal or workspace snapshot publishes as a WorldCommit
- GIVEN a Continuity or workspace extension whose Prolly state root and referenced Mantle CAS (BLAKE3 + Bao) blob closure are durably verified and whose revision fence matches
- WHEN `WorldCommit` capture runs under an admitted retention policy
- THEN Aspen derives the canonical `molten-world-commit-v1` BLAKE3 identity over the immutable core
- AND records a canonical commit receipt binding the Prolly root, Mantle CAS blob refs, and retention cohort.

#### Scenario: Incomplete Mantle CAS blob closure fails snapshot capture closed
- GIVEN a proposed workspace snapshot or `onix.mesh.drop.v1` commit root referencing a Mantle CAS `blake3:` digest that is missing or fails Bao/BLAKE3 verification
- WHEN closure validation runs before commit publication
- THEN capture denies without publishing a `WorldCommit` or advancing any head
- AND emits canonical missing-closure denial evidence.

### Requirement: Retention holds coordinate Mantle CAS GC roots for live snapshots
r[molten.world_commit.mantle_cas_gc_root_coordination] `molten-retention-core` and `molten-node-host` MUST coordinate explicit, auditable GC-root holds for every Mantle CAS blob and Prolly snapshot page reachable from an active personal or workspace `WorldCommit` retention hold. Host garbage collection MUST NOT reclaim blobs covered by an active retention hold. Releasing a hold MUST require affirmative retention-authority evidence and emit canonical hold-release receipts before unreferenced blobs become sweep-eligible, while keeping retention policy evaluation pure inside `molten-retention-core`.

#### Scenario: Active retention hold pins Mantle CAS closure against host GC
- GIVEN a live personal or workspace `WorldCommit` pinned by an admitted `molten-retention-core` retention hold
- WHEN the GC-root coordinator computes protected roots for host garbage collection
- THEN every reachable Prolly subtree and Mantle CAS blob digest in the held commit closure is exported in the canonical GC-root manifest
- AND host sweep sweeps zero blobs belonging to that held closure.

#### Scenario: Hold release without retention authority denies and preserves pins
- GIVEN an active retention hold protecting a workspace time-travel snapshot
- WHEN a release request arrives without valid retention-authority evidence or with a stale hold reference
- THEN `molten-retention-core` denies the release fail-closed
- AND the GC-root manifest retains the snapshot closure unchanged.
