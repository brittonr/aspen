//! Positive and negative tests for `crate::replicated` (Raft-replicated mutex locks, TTL leases,
//! semaphores, counters, leader elections, stale fence rejection, and deterministic snapshot
//! roundtrip).

mod guards;
mod leases;
mod permits;
