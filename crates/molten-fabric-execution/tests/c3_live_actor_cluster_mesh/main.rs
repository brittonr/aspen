//! C3 (`unify-live-fabric-control-and-data-plane`) Phase 5 positive and planted-negative
//! integration tests for `ClusterActorRouter` location-transparent `actor://<namespace>/<key>`
//! routing, dormant wake, Raft failover rerouting, retry deduplication, stale-incarnation
//! rejection, poison-message quarantine, and oversized-envelope denial with canonical Preserves
//! receipts.

// r[verify molten.addressable_actor.location_transparent_cluster_mesh]
// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

#![forbid(unsafe_code)]

#[path = "../mesh/mod.rs"]
mod mesh;

#[test]
fn actor_cluster_routing_dormant_wake_failover_rerouting_and_dedup() -> mesh::TestResult<()> {
    mesh::routing::run_forward_failover_and_dedup()
}

#[test]
fn poison_message_oversized_envelope_advisory_placement_and_divergence_deny_fail_closed() -> mesh::TestResult<()> {
    mesh::denials::run_poison_oversized_advisory_and_divergence_cases()
}
