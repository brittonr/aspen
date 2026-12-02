//! Distinct-process reliability host harness. Each of the three hosts is its own OS process of this
//! test binary, started through the production `Configuration::assemble` → `launch::start` →
//! `Host::serve` path over loopback Iroh, Redb and TCP, from a capability-rooted node root.
//!
//! Operator material is real: a test operator signs the policy and each grant, every node runs the
//! node daemon lifecycle (startup, current run, health) and the coordination bootstrap, and the
//! client signs every invocation. The one test-only input is the node daemon's explicit fixture
//! source, installed per host thread by `readiness::current::fixture_source`. Each cluster claims
//! its ports outside the kernel's ephemeral range for its whole life; every wait is bounded by a
//! deadline.

#[path = "support/client.rs"]
mod client;
#[path = "support/cohort.rs"]
mod cohort;
#[path = "scenarios/diskloss/mod.rs"]
mod diskloss;
#[path = "scenarios/durability.rs"]
mod durability;
#[path = "scenarios/failover.rs"]
mod failover;
#[path = "scenarios/failstop.rs"]
mod failstop;
#[path = "support/hosts.rs"]
mod hosts;
#[path = "scenarios/locality.rs"]
mod locality;
#[path = "scenarios/majority.rs"]
mod majority;
#[path = "support/ports.rs"]
mod ports;
#[path = "support/process.rs"]
mod process;
#[path = "support/provision.rs"]
mod provision;
#[path = "support/register.rs"]
mod register;
#[path = "scenarios/rejoin/scenario.rs"]
mod rejoin;
#[path = "scenarios/replay.rs"]
mod replay;
#[path = "scenarios/survivor.rs"]
mod survivor;
