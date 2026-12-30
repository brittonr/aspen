//! Real cross-architecture live hardware probe implementing [`crate::ports::ComputeOfferPort`].
//!
//! Collects bounded, symlink-safe observations from the host OS and deterministically parses them
//! via [`probe_from_snapshot`] into canonical `molten.compute.offer.v1` offers plus extended
//! [`HostAcceleratorInventory`] records (canonical JSON and Preserves).

#[path = "live_probe/fleet_gres.rs"]
mod catalog;
#[path = "live_probe/codec.rs"]
pub(crate) mod codec;
#[path = "live_probe/parser.rs"]
mod parser;
#[path = "live_probe/snapshot.rs"]
mod raw;

pub mod snapshot {
    pub use super::raw::*;
}

#[cfg(test)]
#[path = "live_probe/tests.rs"]
mod tests;

pub use self::catalog::*;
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

/// Canonical schema identifier for extended host hardware inventory records.
pub const INVENTORY_SCHEMA: &str = "molten.compute.inventory.v1";

/// Classification of one logical CPU core bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CpuCoreKind {
    Performance,
    Efficiency,
    Homogeneous,
}

impl CpuCoreKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Efficiency => "efficiency",
            Self::Homogeneous => "homogeneous",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "performance" => Some(Self::Performance),
            "efficiency" => Some(Self::Efficiency),
            "homogeneous" => Some(Self::Homogeneous),
            _ => None,
        }
    }
}

/// Contiguous bank of logical CPU IDs sharing core class and cluster topology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuCoreBank {
    pub kind: CpuCoreKind,
    pub cluster_id: Option<u32>,
    pub cpu_ids: Vec<u32>,
    pub max_freq_khz: Option<u64>,
    pub capacity: Option<u32>,
}

/// Cross-architecture host CPU topology including P-core / E-core banks and AMX detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuTopology {
    pub architecture: String,
    pub logical_cores: u32,
    pub physical_cores: u32,
    pub model_name: String,
    pub banks: Vec<CpuCoreBank>,
    pub has_amx: bool,
}

/// Host system RAM and unified GPU/TTM memory headroom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryInventory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub free_bytes: u64,
    pub unified_gpu_total_bytes: u64,
    pub unified_gpu_used_bytes: u64,
    pub unified_gpu_headroom_bytes: u64,
}

/// Supported accelerator device classes across Aspen's heterogeneous fleet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AcceleratorKind {
    AmdRocmVulkanGpu,
    TenstorrentBlackhole,
    AmdXdna2Npu,
    NvidiaEgpu,
    AppleG14dGpu,
}

impl AcceleratorKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AmdRocmVulkanGpu => "amd-rocm-vulkan-gpu",
            Self::TenstorrentBlackhole => "tenstorrent-blackhole",
            Self::AmdXdna2Npu => "amd-xdna2-npu",
            Self::NvidiaEgpu => "nvidia-egpu",
            Self::AppleG14dGpu => "apple-g14d-gpu",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "amd-rocm-vulkan-gpu" => Some(Self::AmdRocmVulkanGpu),
            "tenstorrent-blackhole" => Some(Self::TenstorrentBlackhole),
            "amd-xdna2-npu" => Some(Self::AmdXdna2Npu),
            "nvidia-egpu" => Some(Self::NvidiaEgpu),
            "apple-g14d-gpu" => Some(Self::AppleG14dGpu),
            _ => None,
        }
    }
}

/// One discovered hardware accelerator device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceleratorDevice {
    pub id: String,
    pub kind: AcceleratorKind,
    pub vendor: String,
    pub model: String,
    pub arch_target: Option<String>,
    pub device_path: String,
    pub render_node: Option<String>,
    pub vram_total_bytes: u64,
    pub vram_used_bytes: u64,
    pub gtt_total_bytes: u64,
    pub gtt_used_bytes: u64,
    pub is_exclusive: bool,
    pub is_hotplug: bool,
    pub has_kfd: bool,
}

/// Classification of one host fabric/network interconnect link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InterconnectKind {
    Thunderbolt,
    Rdma,
    Ethernet,
    Other,
}

impl InterconnectKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thunderbolt => "thunderbolt",
            Self::Rdma => "rdma",
            Self::Ethernet => "ethernet",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "thunderbolt" => Some(Self::Thunderbolt),
            "rdma" => Some(Self::Rdma),
            "ethernet" => Some(Self::Ethernet),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// One network, Thunderbolt, or RDMA fabric interconnect link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterconnectLink {
    pub name: String,
    pub kind: InterconnectKind,
    pub mtu: u32,
    pub operstate: String,
    pub is_up: bool,
}

/// One DRM display output connector capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayOutput {
    pub connector: String,
    pub status: String,
    pub is_connected: bool,
}

/// Hardware video encoder/decoder engine family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HardwareEncoderKind {
    Vcn,
    Nvenc,
    Avd,
}

impl HardwareEncoderKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vcn => "vcn",
            Self::Nvenc => "nvenc",
            Self::Avd => "avd",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "vcn" => Some(Self::Vcn),
            "nvenc" => Some(Self::Nvenc),
            "avd" => Some(Self::Avd),
            _ => None,
        }
    }
}

/// One discovered hardware media encoder/decoder device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareEncoder {
    pub kind: HardwareEncoderKind,
    pub device_path: String,
    pub label: String,
}

/// Extended cross-architecture host hardware inventory emitted alongside `molten.compute.offer.v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAcceleratorInventory {
    pub schema: String,
    pub host_id: String,
    pub observed_at: u64,
    pub cpu: CpuTopology,
    pub memory: MemoryInventory,
    pub accelerators: Vec<AcceleratorDevice>,
    pub interconnects: Vec<InterconnectLink>,
    pub display_outputs: Vec<DisplayOutput>,
    pub hardware_encoders: Vec<HardwareEncoder>,
}

impl HostAcceleratorInventory {
    /// Render deterministic canonical JSON for operator CLI and telemetry consumption.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        codec::render_inventory_json(self)
    }

    /// Encode this inventory as a canonical Preserves record with its `blake3:` content ref.
    ///
    /// # Errors
    /// Returns [`molten_node_host::error::Failure`] if canonical hashing fails.
    pub fn to_preserves(&self) -> molten_node_host::error::Result<crate::canonical::Record> {
        codec::encode_preserves(self)
    }

    /// Decode a canonical Preserves inventory record.
    ///
    /// # Errors
    /// Returns [`molten_node_host::error::Failure`] if the record shape or field types are invalid.
    pub fn from_preserves(value: &preserves::IOValue) -> molten_node_host::error::Result<Self> {
        codec::decode_preserves(value)
    }
}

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
            time,
            next_revision: 1,
            last_topology_digest: None,
            last_inventory: None,
        }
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
        let snapshot = collect_live_host_snapshot(self.host_id_override.as_deref());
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
