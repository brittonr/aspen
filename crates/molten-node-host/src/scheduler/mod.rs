//! Periodic compute-offer publisher, reservation ledger, and bounded host-inspection / cgroup v2
//! filesystem primitives for Aspen nodes.

#[path = "ledger.rs"]
mod book;
#[path = "offer.rs"]
mod emit;
pub(crate) mod probe;
#[path = "cgroup.rs"]
mod slice;
#[cfg(test)]
mod tests;
#[path = "agent.rs"]
mod worker;

pub use book::ComputeAgentConfig;
pub use book::ComputeMetricsSnapshot;
pub use book::ComputeOfferPublishOutcome;
pub use book::ComputeReservationLedger;
pub use book::HostReservationDeductions;
pub use worker::ComputeAgent;

/// Default periodic compute offer publication cadence (2 seconds).
pub const DEFAULT_OFFER_PUBLISH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);
/// Default periodic compute offer publication cadence in milliseconds.
pub const DEFAULT_OFFER_PUBLISH_INTERVAL_MS: u64 = 2_000;
/// Default compute offer validity horizon in seconds.
pub const DEFAULT_OFFER_TTL_SECS: u64 = 10;
/// Default live Kiln-compatible compute offer file path emitted by `molten compute serve`.
pub const DEFAULT_COMPUTE_OFFER_PATH: &str = "/run/molten/compute-offer.v1.json";
/// Maximum serialized byte size admitted for live compute offer publication (64 KiB, matching
/// Kiln's `MAX_PRESSURE_PROBE_BYTES`).
pub const MAX_COMPUTE_OFFER_PUBLISH_BYTES: usize = 65_536;
/// Minimum allowed periodic publish interval for `molten compute serve` (1 second).
pub const MIN_SERVE_INTERVAL_SECS: u64 = 1;
/// Maximum allowed periodic publish interval for `molten compute serve` (1 hour).
pub const MAX_SERVE_INTERVAL_SECS: u64 = 3_600;
/// Hard bound on entries returned from one host `/sys` or `/dev` directory scan.
pub const MAX_HOST_PROBE_ENTRIES: usize = 256;
/// Hard bound on bytes read from one `/proc` or `/sys` virtual file (256 KiB).
pub const MAX_HOST_PROBE_FILE_BYTES: usize = 262_144;
/// Hard bound on retained reservation ledger entries.
pub const MAX_LEDGER_RESERVATIONS: usize = molten_core::compute_capacity::MAX_ITEMS;

/// Bounded, symlink-safe host sysfs/procfs/devfs reading and cgroup v2 materialization helpers.
///
/// Centralizes OS boundary operations in `molten-node-host` so `molten-compute-capacity` remains
/// free of ambient unsorted directory reads and ambient wall-clock calls.
pub mod host_fs {
    pub use super::emit::publish_compute_offer_atomic;
    pub use super::probe::free_storage_mib;
    pub use super::probe::is_cgroup_v2_delegated;
    pub use super::probe::is_cgroup_v2_delegated_in;
    pub use super::probe::is_device_node_present;
    pub use super::probe::list_dir_names_sorted;
    pub use super::probe::list_dir_names_with_prefix_sorted;
    pub use super::probe::now_epoch_millis;
    pub use super::probe::now_epoch_seconds;
    pub use super::probe::read_bounded_nul_separated_text;
    pub use super::probe::read_bounded_text;
    pub use super::probe::read_hostname;
    pub use super::probe::read_symlink_basename;
    pub use super::slice::enroll_pid_in_cgroup_v2;
    pub use super::slice::is_valid_cgroup_leaf;
    pub use super::slice::materialize_cgroup_v2;
    pub use super::slice::teardown_cgroup_v2;
    pub use super::slice::validate_cgroup_v2_leaf;
}
