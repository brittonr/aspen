//! Distinct-process reliability host harness. Each of the three hosts is its own OS process of this
//! test binary, started through the production `Configuration::assemble` → `launch::start` →
//! `Host::serve` path over loopback Iroh, Redb and TCP, from a capability-rooted node root.
//!
//! Operator material is real: a test operator signs the policy and each grant, every node runs the
//! node daemon lifecycle (startup, current run, health) and the coordination bootstrap, and the
//! client signs every invocation. The one test-only input is the node daemon's explicit fixture
//! source, installed per host thread by `readiness::current::fixture_source`. Ports come from the
//! OS; every wait is bounded by a deadline.

mod client;
mod cluster;
mod cohort;
mod durability;
mod election;
mod failstop;
mod process;
mod provision;
mod replay;
mod teardown;
