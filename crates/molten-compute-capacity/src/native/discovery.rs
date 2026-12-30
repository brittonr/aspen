//! Real cross-architecture live hardware probe implementing [`crate::ports::ComputeOfferPort`].
//!
//! Collects bounded, symlink-safe observations from the host OS and deterministically parses them
//! via [`probe_from_snapshot`] into canonical `molten.compute.offer.v1` offers plus extended
//! [`HostAcceleratorInventory`] records (canonical JSON and Preserves).

mod catalog;
pub(crate) mod codec;
mod model;
mod parser;
mod raw;

pub mod snapshot {
    pub use super::raw::*;
}

#[cfg(test)]
mod tests;

pub use self::catalog::*;
pub use self::model::*;
pub use self::parser::probe_from_snapshot;
pub use self::raw::AccelDeviceSnapshot;
pub use self::raw::CpuSysfsEntry;
pub use self::raw::DrmCardSnapshot;
pub use self::raw::HostSysfsSnapshot;
pub use self::raw::InfinibandDeviceSnapshot;
pub use self::raw::NetLinkSnapshot;
pub use self::raw::NvidiaGpuSnapshot;
pub use self::raw::TenstorrentChipSnapshot;
pub use self::raw::VideoDeviceSnapshot;
pub use self::raw::collect_live_host_snapshot;
pub use self::raw::collect_live_host_snapshot_with_work_root;

/// Authority and lease-horizon configuration for live or snapshot-based probes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeConfig {
    pub authority_id: String,
    pub host_incarnation: String,
    pub device_incarnation: String,
    pub offer_ttl_ticks: u64,
    pub label_authority: molten_core::fabric_membership::LabelAuthority,
    pub topology_generation: u64,
}

impl ProbeConfig {
    /// Construct a default verified probe configuration for `authority_id`.
    #[must_use]
    pub fn new(authority_id: impl Into<String>) -> Self {
        Self {
            authority_id: authority_id.into(),
            host_incarnation: String::from("host-inc-1"),
            device_incarnation: String::from("dev-inc-1"),
            offer_ttl_ticks: 10,
            label_authority: molten_core::fabric_membership::LabelAuthority::Measured,
            topology_generation: 1,
        }
    }
}

/// Combined output of one hardware probe: canonical offer, extended inventory, and content ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedHostCapacity {
    pub offer: molten_core::compute_capacity::Offer,
    pub inventory: HostAcceleratorInventory,
    pub inventory_ref: String,
}

/// Explicit wall-clock seconds adapter delegating to `molten-node-host` boundary.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostEpochClock;

impl crate::ports::ComputeTimePort for HostEpochClock {
    fn now_ticks(&self) -> molten_transport_fabric::fabric::FabricPortResult<u64> {
        Ok(molten_node_host::compute_agent::host_fs::now_epoch_seconds())
    }
}

/// Real live-host hardware probe implementing [`crate::ports::ComputeOfferPort`].
#[derive(Debug, Clone)]
pub struct LiveHostComputeProbe<T: crate::ports::ComputeTimePort = HostEpochClock> {
    config: ProbeConfig,
    host_id_override: Option<String>,
    work_root: Option<std::path::PathBuf>,
    time: T,
    next_revision: u64,
    last_topology_digest: Option<String>,
    last_inventory: Option<HostAcceleratorInventory>,
}

impl LiveHostComputeProbe<HostEpochClock> {
    /// Construct a live host probe using the OS epoch clock boundary.
    #[must_use]
    pub fn new(config: ProbeConfig, host_id_override: Option<String>) -> Self {
        Self::with_clock(config, host_id_override, HostEpochClock)
    }
}

impl<T: crate::ports::ComputeTimePort> LiveHostComputeProbe<T> {
    /// Construct a live host probe with an explicit [`crate::ports::ComputeTimePort`].
    #[must_use]
    pub fn with_clock(config: ProbeConfig, host_id_override: Option<String>, time: T) -> Self {
        Self {
            config,
            host_id_override,
            work_root: None,
            time,
            next_revision: 1,
            last_topology_digest: None,
            last_inventory: None,
        }
    }

    /// Configure an explicit compute work root directory for `statvfs` free-storage probing.
    #[must_use]
    pub fn with_work_root(mut self, work_root: std::path::PathBuf) -> Self {
        self.work_root = Some(work_root);
        self
    }

    /// Borrow the most recently probed [`HostAcceleratorInventory`], if any.
    #[must_use]
    pub const fn last_inventory(&self) -> Option<&HostAcceleratorInventory> {
        self.last_inventory.as_ref()
    }

    /// Current monotonic topology generation tracked by this probe.
    #[must_use]
    pub const fn topology_generation(&self) -> u64 {
        self.config.topology_generation
    }

    /// Most recently computed canonical topology digest, if any.
    #[must_use]
    pub fn last_topology_digest(&self) -> Option<&str> {
        self.last_topology_digest.as_deref()
    }

    /// Perform one real live probe of the running host OS and return both canonical offer and
    /// extended [`HostAcceleratorInventory`].
    pub fn probe_now(&mut self) -> molten_transport_fabric::fabric::FabricPortResult<ProbedHostCapacity> {
        let snapshot =
            collect_live_host_snapshot_with_work_root(self.host_id_override.as_deref(), self.work_root.as_deref());
        self.probe_snapshot(&snapshot)
    }

    /// Deterministically advance revision and topology generation from an explicit
    /// [`HostSysfsSnapshot`], bumping `topology_generation` whenever the accelerator/interconnect
    /// topology digest changes.
    pub fn probe_snapshot(
        &mut self,
        snapshot: &HostSysfsSnapshot,
    ) -> molten_transport_fabric::fabric::FabricPortResult<ProbedHostCapacity> {
        let observed_at = self.time.now_ticks()?;
        let revision = self.next_revision;
        let mut probed = probe_from_snapshot(snapshot, &self.config, revision, observed_at)?;
        let digest = compute_topology_digest(&probed.inventory)
            .map_err(molten_transport_fabric::fabric::FabricPortError::from)?;
        if self.last_topology_digest.as_deref().is_some_and(|prev| prev != digest) {
            self.config.topology_generation = self.config.topology_generation.saturating_add(1);
            probed = probe_from_snapshot(snapshot, &self.config, revision, observed_at)?;
        }
        self.next_revision = self.next_revision.saturating_add(1);
        self.last_topology_digest = Some(digest);
        self.last_inventory = Some(probed.inventory.clone());
        Ok(probed)
    }
}

impl<T: crate::ports::ComputeTimePort> crate::ports::ComputeOfferPort for LiveHostComputeProbe<T> {
    fn next_offer(
        &mut self,
    ) -> molten_transport_fabric::fabric::FabricPortResult<Option<molten_core::compute_capacity::Offer>> {
        self.probe_now().map(|probed| Some(probed.offer))
    }
}
