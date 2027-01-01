//! Multi-node deterministic simulation and chaos qualification harness (`128+` seeds).
//!
//! Zero-external-dependency seeded [`SplitMix64`] PRNG + canonical repro tokens
//! (`aspen-chaos-v1:seed=<16-hex>`) driving 3-node and 5-node simulated fabric clusters
//! with asymmetric partitions, drops/delays/duplicates/out-of-order delivery, `SIGKILL`
//! crashes & restarts, mandatory `single-member-disk-loss` snapshot/log rebuild, and
//! end-to-end `B -> C -> B` actor failover.

mod crossisa;
mod fabric;
mod fault;
mod journal;
mod oracle;
mod single;
mod types;

#[cfg(test)]
mod tests;

pub use crossisa::*;
pub use fault::*;
pub use single::*;
pub use types::*;
