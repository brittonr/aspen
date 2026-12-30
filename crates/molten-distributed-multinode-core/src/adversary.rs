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

pub use crossisa::run_cross_isa_chaos_seed;
pub use crossisa::run_cross_isa_qualification_campaign;
pub use crossisa::verify_cross_isa_seed_determinism;
pub use fault::ChaosHarnessError;
pub use fault::InvariantViolation;
pub use single::run_chaos_seed;
pub use single::run_qualification_campaign;
pub use single::verify_seed_determinism;
pub use types::CHAOS_REPRO_PREFIX;
pub use types::ChaosCampaignReport;
pub use types::ChaosFaultProbe;
pub use types::ChaosFaultStats;
pub use types::ChaosRunConfig;
pub use types::ChaosSeedReport;
pub use types::ChaosTraceEvent;
pub use types::ClusterSize;
pub use types::CrossIsaCampaignReport;
pub use types::CrossIsaFleetConfig;
pub use types::CrossIsaMigrationHop;
pub use types::CrossIsaSeedReport;
pub use types::DEFAULT_SIM_LEASE_TICKS;
pub use types::HETEROGENEOUS_FLEET_5;
pub use types::SimNodeArch;
pub use types::SplitMix64;
pub use types::format_repro_token;
pub use types::parse_repro_token;
