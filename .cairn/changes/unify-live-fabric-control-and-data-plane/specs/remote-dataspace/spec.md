## ADDED Requirements

### Requirement: Federated dataspace syncs capability-scoped assertions with atomic per-facet convergent retraction
r[molten.remote_dataspace.live_federated_mesh_sync] Aspen MUST wire `molten-dataspace-core` assertions, retractions, and bounded Preserves record-pattern `Observe` subscriptions across nodes over `IrohPeerMesh` and an Aspen-scoped `/iroh-gossip/1` handler (driving `iroh_gossip::proto::State` directly or suppressing stock `GossipAddressLookup` and plaintext `EndpointAddr`/relay URL peer data so gossip NEVER leaks fresh peer addresses outside C1's per-recipient-scope `EncryptedSignedHintLookup`) with capability-checked interest filtering. Each remote peer's assertions MUST be owned by a session-generation-fenced local facet with bounded lease authority: upon an explicit `Disconnect`, `LeaseExpired`, or `AuthorityRevoked` input, the receiving node MUST atomically retract all assertions owned by that local facet in one deterministic turn (`RuntimeTurnCause::Cleanup`), fence out old-session retransmissions, and converge to the exact live assertion set once asymmetric partitions heal or sessions reconnect.

#### Scenario: Asymmetric partition, disconnect, reconnect-before-expiry, and revocation-during-catch-up converge cleanly without address leakage
- GIVEN nodes A, B, and C subscribing with capability-admitted record patterns where node B asserts `<service "db" "ready">`, plus an admitted peer D outside node B's `allowed_recipient_scope` with live gossip active
- WHEN node B rebinds to a new IP address while live gossip runs, and an asymmetric partition isolates B from A (triggering atomic per-facet lease-expiry retraction on A) while B stays connected to C, or B reconnects before expiry, or B's grant is revoked during catch-up
- THEN peer D learns zero fresh addresses for node B from gossip peer data or lookup, each receiving facet retracts atomically on its own disconnect/expiry/revocation input, old-session frames are fenced, and all reachable replicas converge on the exact authorized live state after healing.

#### Scenario: Unauthorized remote assertion or over-bound pattern is denied before routing
- GIVEN a remote peer attempting to assert or observe a namespace outside its UCAN grant or exceeding pattern depth/position/quota bounds
- WHEN federated dataspace admission evaluates the frame
- THEN the operation is denied fail-closed and no local dataspace state is mutated.
