//! Pure host sysfs/procfs/devfs snapshot types and bounded real-OS collector.

mod probes;
mod sysfs;

pub use self::sysfs::collect_live_host_snapshot;
pub use self::sysfs::collect_live_host_snapshot_with_work_root;

/// Hard cap on logical CPUs scanned from `/sys/devices/system/cpu`.
pub const MAX_SCANNED_CPUS: usize = 256;

/// Raw per-CPU sysfs topology attributes for one logical CPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuSysfsEntry {
    pub cpu_id: u32,
    pub cluster_id: Option<u32>,
    pub core_cpus_list: Option<String>,
    pub cpu_capacity: Option<u32>,
    pub max_freq_khz: Option<u64>,
    pub midr_el1: Option<String>,
}

/// Raw DRM card attributes observed from `/sys/class/drm/card*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmCardSnapshot {
    pub card_name: String,
    pub render_node: Option<String>,
    pub vendor_hex: Option<String>,
    pub device_hex: Option<String>,
    pub vram_total_bytes: Option<u64>,
    pub vram_used_bytes: Option<u64>,
    pub gtt_total_bytes: Option<u64>,
    pub gtt_used_bytes: Option<u64>,
    pub driver_name: Option<String>,
    pub compatible: Option<String>,
    pub kfd_gfx_target: Option<String>,
}

/// Raw Tenstorrent accelerator chip observed from `/dev/tenstorrent/*` and
/// `/sys/class/tenstorrent/*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenstorrentChipSnapshot {
    pub index: u32,
    pub device_path: String,
    pub vendor_hex: Option<String>,
    pub device_hex: Option<String>,
    pub card_type: Option<String>,
}

/// Raw `/dev/accel/accel*` device observed from `/sys/class/accel/*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccelDeviceSnapshot {
    pub name: String,
    pub device_path: String,
    pub driver_name: Option<String>,
}

/// Raw NVIDIA GPU observed from `/dev/nvidia[0-9]*` and `/proc/driver/nvidia/gpus/*/information`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NvidiaGpuSnapshot {
    pub index: u32,
    pub device_path: String,
    pub information_text: Option<String>,
    pub vram_total_bytes: Option<u64>,
}

/// Raw video4linux device observed from `/dev/video*` and `/sys/class/video4linux/*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoDeviceSnapshot {
    pub device_path: String,
    pub name: String,
}

/// Raw network interface observed from `/sys/class/net/*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetLinkSnapshot {
    pub name: String,
    pub mtu: Option<u32>,
    pub operstate: Option<String>,
}

/// Raw InfiniBand / RDMA device observed from
/// `/sys/class/infiniband/<dev>/ports/1/{state,active_mtu}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfinibandDeviceSnapshot {
    pub name: String,
    pub mtu: Option<u32>,
    pub state: Option<String>,
}

/// Pure, serializable-free snapshot of host OS hardware files consumed by `probe_from_snapshot`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostSysfsSnapshot {
    pub host_id: String,
    pub architecture: String,
    pub meminfo: String,
    pub cpuinfo: String,
    pub cpu_entries: Vec<CpuSysfsEntry>,
    pub device_tree_compatible: Option<String>,
    pub has_kfd: bool,
    pub drm_cards: Vec<DrmCardSnapshot>,
    pub drm_connectors: Vec<(String, String)>,
    pub tenstorrent_chips: Vec<TenstorrentChipSnapshot>,
    pub accel_devices: Vec<AccelDeviceSnapshot>,
    pub nvidia_gpus: Vec<NvidiaGpuSnapshot>,
    pub video_devices: Vec<VideoDeviceSnapshot>,
    pub net_links: Vec<NetLinkSnapshot>,
    pub infiniband_devices: Vec<InfinibandDeviceSnapshot>,
    pub free_storage_mib: Option<u64>,
    pub cgroup_v2_delegated: bool,
}
