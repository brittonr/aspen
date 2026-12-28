## ADDED Requirements

### Requirement: Advisory liveness probes feed Raft-committed authoritative membership and placement epochs
r[molten.fabric_membership.live_liveness_and_epoch_placement] Aspen MUST provide a live `MeshMembershipProvider` (`crates/molten-runtime-shell/src/membership/`) where authenticated Iroh liveness probes/gossip remain strictly advisory observations and ONLY Raft-committed `(membership_epoch, placement_epoch)` transitions confer membership or placement authority. Peer joins, drains, and failure suspicions MUST trigger deterministic placement plans without relying on manual `replace_snapshot` calls, and unauthenticated or revoked probes MUST be rejected fail-closed without altering membership epochs.

#### Scenario: Crashed node suspicion commits a new Raft membership epoch and deterministic placement plan
- GIVEN a 3-node live cluster running `MeshMembershipProvider`
- WHEN node C stops responding beyond the bounded suspicion/failure window
- THEN the advisory failure observation triggers a Raft-committed membership epoch marking node C unavailable and emitting a deterministic placement plan reassigning node C's workloads.

#### Scenario: Advisory probe alone or unauthenticated liveness message cannot confer or revoke authority
- GIVEN an unauthenticated or revoked peer emitting forged join/suspect messages, or an advisory liveness probe not yet committed in Raft
- WHEN placement admission evaluates membership authority
- THEN forged messages are rejected fail-closed and uncommitted liveness observations confer zero placement authority.
