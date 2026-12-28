## ADDED Requirements

### Requirement: Addressable actors route location-transparently and fail over with Raft incarnation fencing
r[molten.addressable_actor.location_transparent_cluster_mesh] Aspen MUST generalize `addressable_actor` beyond `molten-addressable-counter` into a location-transparent cluster actor mesh (`ClusterActorRouter` in `crates/molten-runtime-shell/src/actor/`) addressing arbitrary admitted actors by `actor://<namespace>/<key>`. Placement and incarnation fencing MUST be backed by replicated Raft and committed membership epochs so callers on any node route over `IrohPeerMesh`, dormant actors wake from durable snapshots, owner loss triggers fenced failover to a healthy node, and duplicate logical requests return idempotent canonical outcomes while preserving post-effect uncertainty.

#### Scenario: Cross-node actor call survives owner kill and deduplicates retry
- GIVEN an admitted stateful actor placed on node B and invoked from node A with logical request ID `req-1`
- WHEN node B processes `req-1`, checkpoints, is killed via `SIGKILL`, and node A retries `req-1` after Raft-fenced failover wakes the actor on node C
- THEN node C restores the durable checkpoint at a higher incarnation and returns the exact original deduplicated result without re-applying the mutation.

#### Scenario: Isolated former owner cannot commit under stale incarnation
- GIVEN node B partitioned after Raft reassigns `actor://<namespace>/<key>` to node C at incarnation `I+1`
- WHEN node B attempts to commit a state transition or external effect under incarnation `I`
- THEN the incarnation fence denies the commit fail-closed.
