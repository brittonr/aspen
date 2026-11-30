//! The loopback benchmark harness of the default-off consensus fast path (task 15).
//!
//! Each typed benchmark profile (`config/consensus-fastpath/benchmark-profile.ncl`, mirrored in
//! `profile`) runs its four arms on the distinct-process loopback cluster of the live tests, one
//! fresh cluster per arm: the base replica with no service, the acceleration-disabled service, the
//! fixed-attempt diagnostic service that attempts every command fast, and the adaptive service
//! routed by the adaptive loopback routing profile (`route`). Every arm runs the same warm-up,
//! sequential latency puts, one batch of puts with a shared hot key, and the profile's fault
//! schedule, and records latency (p50, p99, max), throughput, CPU, memory, network bytes,
//! contention, and failure-recovery time (`run`, over the procfs probe in `probe`).
//!
//! `record` turns the runs into one canonical benchmark record in a fast-path evidence ledger,
//! written as a run directory and verified offline. The record is labelled loopback,
//! environment-unbound, and non-claim, with an inconclusive verdict against the profile's
//! unaccepted threshold set; the offline verifier refuses any record that claims a benefit or
//! names an accepted threshold. Fed to the production verdict, it denies.
//!
//! Non-claims: loopback numbers are diagnostic only. They make no benefit, threshold, production,
//! cross-host, or RTT-bound claim; no threshold is accepted (H3) and no environment is declared
//! (H1). This module is test-only and exists only where the loopback harness selection compiles.

use super::*;

mod probe;
mod profile;
mod record;
mod route;
mod run;
mod tests;

pub(super) use route::ArmRoute;
