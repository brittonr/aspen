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

mod scenarios;
mod support;

use self::support::client;
use self::support::cohort;
use self::support::hosts;
use self::support::ports;
use self::support::process;
use self::support::provision;
use self::support::register;
