//! Kiln-compatible `molten.compute.offer.v1` GRES data types and wire-tag enums.

/// Strongly-typed accelerator hardware classes matching Kiln's `AcceleratorKind` wire tags.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
#[derive(Hash)]
#[octet::sealed_enum]
pub enum FleetAcceleratorKind {
    AmdRocmGpu,
    NvidiaCudaGpu,
    TenstorrentBlackhole,
    AmdXdnaNpu,
    AppleG14dGpu,
    AppleAmx,
    NvidiaGb10,
    AvdMediaEncoder,
}

impl FleetAcceleratorKind {
    /// Canonical snake_case wire label matching Kiln's `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AmdRocmGpu => "amd_rocm_gpu",
            Self::NvidiaCudaGpu => "nvidia_cuda_gpu",
            Self::TenstorrentBlackhole => "tenstorrent_blackhole",
            Self::AmdXdnaNpu => "amd_xdna_npu",
            Self::AppleG14dGpu => "apple_g14d_gpu",
            Self::AppleAmx => "apple_amx",
            Self::NvidiaGb10 => "nvidia_gb10",
            Self::AvdMediaEncoder => "avd_media_encoder",
        }
    }
}

/// Hot-plug lifecycle state matching Kiln's `HotplugState` wire tags.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
#[derive(Hash)]
#[octet::sealed_enum]
pub enum FleetHotplugState {
    Attached,
    Detaching,
    Detached,
    Faulted,
}

impl FleetHotplugState {
    /// Canonical snake_case wire label matching Kiln's `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Attached => "attached",
            Self::Detaching => "detaching",
            Self::Detached => "detached",
            Self::Faulted => "faulted",
        }
    }
}

/// Peer interconnect transport matching Kiln's `InterconnectKind` wire tags.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
#[derive(Hash)]
#[octet::sealed_enum]
pub enum FleetInterconnectKind {
    Thunderbolt,
    Rdma,
    RoceV2,
    InfiniBand,
    Ethernet,
}

impl FleetInterconnectKind {
    /// Canonical snake_case wire label matching Kiln's `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thunderbolt => "thunderbolt",
            Self::Rdma => "rdma",
            Self::RoceV2 => "roce_v2",
            Self::InfiniBand => "infini_band",
            Self::Ethernet => "ethernet",
        }
    }
}

/// Directed peer interconnect link matching Kiln's `InterconnectLink`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FleetInterconnectLink {
    pub peer_host: String,
    pub transport: FleetInterconnectKind,
    pub mtu_bytes: u32,
    pub bandwidth_gbps: u32,
    pub healthy: bool,
}

/// One accelerator GRES descriptor matching Kiln's `AcceleratorGresDescriptor`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FleetAcceleratorGresDescriptor {
    pub device_id: String,
    pub kind: FleetAcceleratorKind,
    pub label: Option<String>,
    pub vram_total_mib: u64,
    pub vram_used_mib: u64,
    pub compute_util_permille: u16,
    pub unified_memory_pool: bool,
    pub hotplug_state: FleetHotplugState,
    pub generation_epoch: u64,
}

/// Compact advertised view summary projected from `molten_core::compute_capacity::View`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FleetResourceViewSummary {
    pub id: String,
    pub granularity: String,
    pub backing_pools: Vec<String>,
    pub is_grouping_enforced: bool,
}

/// Kiln-compatible `molten.compute.offer.v1` host GRES offer projection.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FleetResourceOfferV1 {
    pub schema: String,
    pub host_id: String,
    pub revision: u64,
    pub topology_generation: u64,
    pub observed_at_ms: u64,
    pub free_cpu_cores: u32,
    pub free_memory_mib: u64,
    pub total_memory_mib: u64,
    pub free_storage_mib: u64,
    pub cgroup_v2_delegated: bool,
    pub accelerators: Vec<FleetAcceleratorGresDescriptor>,
    pub warm_model_digests: std::collections::BTreeSet<String>,
    pub kv_cache_prefixes: std::collections::BTreeSet<String>,
    pub peer_links: Vec<FleetInterconnectLink>,
    pub views: Vec<FleetResourceViewSummary>,
}
