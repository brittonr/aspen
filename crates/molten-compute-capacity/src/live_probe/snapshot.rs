//! Pure host sysfs/procfs/devfs snapshot types and bounded real-OS collector.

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
}

/// Collect a live, bounded, symlink-safe [`HostSysfsSnapshot`] from the real running host OS.
#[must_use]
pub fn collect_live_host_snapshot(host_id_override: Option<&str>) -> HostSysfsSnapshot {
    let host_id = host_id_override
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(molten_node_host::compute_agent::host_fs::read_hostname);
    let architecture = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    let meminfo =
        molten_node_host::compute_agent::host_fs::read_bounded_text(std::path::Path::new("/proc/meminfo"), 65_536)
            .unwrap_or_default();
    let cpuinfo =
        molten_node_host::compute_agent::host_fs::read_bounded_text(std::path::Path::new("/proc/cpuinfo"), 262_144)
            .unwrap_or_default();
    let device_tree_compatible = molten_node_host::compute_agent::host_fs::read_bounded_nul_separated_text(
        std::path::Path::new("/proc/device-tree/compatible"),
        4_096,
    );
    let has_kfd = molten_node_host::compute_agent::host_fs::is_device_node_present(std::path::Path::new("/dev/kfd"));
    let cpu_entries = collect_cpu_entries();
    let (drm_cards, drm_connectors) = collect_drm_entries();
    let tenstorrent_chips = collect_tenstorrent_chips();
    let accel_devices = collect_accel_devices();
    let nvidia_gpus = collect_nvidia_gpus();
    let video_devices = collect_video_devices();
    let net_links = collect_net_links();
    let infiniband_devices = collect_infiniband_devices();

    HostSysfsSnapshot {
        host_id,
        architecture,
        meminfo,
        cpuinfo,
        cpu_entries,
        device_tree_compatible,
        has_kfd,
        drm_cards,
        drm_connectors,
        tenstorrent_chips,
        accel_devices,
        nvidia_gpus,
        video_devices,
        net_links,
        infiniband_devices,
    }
}

fn collect_cpu_entries() -> Vec<CpuSysfsEntry> {
    let cpu_root = std::path::Path::new("/sys/devices/system/cpu");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_with_prefix_sorted(
        cpu_root,
        "cpu",
        MAX_SCANNED_CPUS as u64,
    );
    let mut entries = Vec::with_capacity(names.len());
    for name in names {
        let Some(suffix) = name.strip_prefix("cpu") else {
            continue;
        };
        if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(cpu_id) = suffix.parse::<u32>() else {
            continue;
        };
        let base = cpu_root.join(&name);
        let topo = base.join("topology");
        let cluster_id = read_trimmed(&topo.join("cluster_id")).and_then(|s| s.parse::<u32>().ok());
        let core_cpus_list = read_trimmed(&topo.join("core_cpus_list"));
        let cpu_capacity = read_trimmed(&base.join("cpu_capacity")).and_then(|s| s.parse::<u32>().ok());
        let max_freq_khz = read_trimmed(&base.join("cpufreq/cpuinfo_max_freq")).and_then(|s| s.parse::<u64>().ok());
        let midr_el1 = read_trimmed(&base.join("regs/identification/midr_el1"));
        entries.push(CpuSysfsEntry {
            cpu_id,
            cluster_id,
            core_cpus_list,
            cpu_capacity,
            max_freq_khz,
            midr_el1,
        });
    }
    entries.sort_by_key(|entry| entry.cpu_id);
    entries
}

fn collect_drm_entries() -> (Vec<DrmCardSnapshot>, Vec<(String, String)>) {
    let drm_root = std::path::Path::new("/sys/class/drm");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(drm_root, 128);
    let kfd_targets_by_minor = collect_kfd_gfx_targets_by_minor();

    let mut cards = Vec::with_capacity(names.len());
    let mut connectors = Vec::with_capacity(names.len());
    for name in names {
        if let Some(rest) = name.strip_prefix("card") {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                let dev_dir = drm_root.join(&name).join("device");
                let driver_name =
                    molten_node_host::compute_agent::host_fs::read_symlink_basename(&dev_dir.join("driver"))
                        .or_else(|| parse_uevent_driver(&dev_dir.join("uevent")));
                let vendor_hex = read_trimmed(&dev_dir.join("vendor"));
                let compatible = molten_node_host::compute_agent::host_fs::read_bounded_nul_separated_text(
                    &dev_dir.join("of_node/compatible"),
                    1_024,
                );
                let render_name = molten_node_host::compute_agent::host_fs::list_dir_names_with_prefix_sorted(
                    &dev_dir.join("drm"),
                    "renderD",
                    8,
                )
                .into_iter()
                .next();
                let render_minor = render_name
                    .as_deref()
                    .and_then(|rn| rn.strip_prefix("renderD"))
                    .and_then(|digits| digits.parse::<u32>().ok());
                let is_amd = vendor_hex.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("0x1002"))
                    || driver_name.as_deref().is_some_and(|d| d.eq_ignore_ascii_case("amdgpu"));
                let kfd_gfx_target = if is_amd {
                    render_minor.and_then(|minor| kfd_targets_by_minor.get(&minor).cloned())
                } else {
                    None
                };
                cards.push(DrmCardSnapshot {
                    card_name: name.clone(),
                    render_node: render_name.map(|rn| format!("/dev/dri/{rn}")),
                    vendor_hex,
                    device_hex: read_trimmed(&dev_dir.join("device")),
                    vram_total_bytes: read_u64(&dev_dir.join("mem_info_vram_total")),
                    vram_used_bytes: read_u64(&dev_dir.join("mem_info_vram_used")),
                    gtt_total_bytes: read_u64(&dev_dir.join("mem_info_gtt_total")),
                    gtt_used_bytes: read_u64(&dev_dir.join("mem_info_gtt_used")),
                    driver_name,
                    compatible,
                    kfd_gfx_target,
                });
            } else if rest.contains('-') {
                let status =
                    read_trimmed(&drm_root.join(&name).join("status")).unwrap_or_else(|| String::from("unknown"));
                connectors.push((name, status));
            }
        }
    }
    (cards, connectors)
}

fn collect_kfd_gfx_targets_by_minor() -> std::collections::BTreeMap<u32, String> {
    const MAX_KFD_NODES: u64 = 64;
    let nodes_root = std::path::Path::new("/sys/class/kfd/kfd/topology/nodes");
    molten_node_host::compute_agent::host_fs::list_dir_names_sorted(nodes_root, MAX_KFD_NODES)
        .into_iter()
        .filter_map(|name| {
            let props_path = nodes_root.join(&name).join("properties");
            let text = molten_node_host::compute_agent::host_fs::read_bounded_text(&props_path, 16_384)?;
            let mut gfx_ver: Option<u64> = None;
            let mut render_minor: Option<u32> = None;
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("gfx_target_version ") {
                    gfx_ver = val.trim().parse::<u64>().ok();
                } else if let Some(val) = line.strip_prefix("drm_render_minor ") {
                    render_minor = val.trim().parse::<u32>().ok();
                }
            }
            let (Some(minor), Some(ver)) = (render_minor, gfx_ver) else {
                return None;
            };
            if minor == 0 || ver == 0 {
                return None;
            }
            let major = ver / 10_000;
            let minor_v = (ver / 100) % 100;
            let stepping = ver % 100;
            Some((minor, format!("gfx{major}{minor_v:x}{stepping:x}")))
        })
        .collect()
}

fn collect_tenstorrent_chips() -> Vec<TenstorrentChipSnapshot> {
    const MAX_TENSTORRENT_CHIPS: u64 = 64;
    let dev_root = std::path::Path::new("/dev/tenstorrent");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(dev_root, MAX_TENSTORRENT_CHIPS);
    let mut chips = Vec::with_capacity(names.len());
    for name in names {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(index) = name.parse::<u32>() else {
            continue;
        };
        let dev_path = dev_root.join(&name);
        if !molten_node_host::compute_agent::host_fs::is_device_node_present(&dev_path) {
            continue;
        }
        let sys_dir = std::path::PathBuf::from(format!("/sys/class/tenstorrent/tenstorrent!{index}"));
        chips.push(TenstorrentChipSnapshot {
            index,
            device_path: format!("/dev/tenstorrent/{index}"),
            vendor_hex: read_trimmed(&sys_dir.join("device/vendor")),
            device_hex: read_trimmed(&sys_dir.join("device/device")),
            card_type: read_trimmed(&sys_dir.join("tt_card_type")),
        });
    }
    chips.sort_by_key(|chip| chip.index);
    chips
}

fn collect_accel_devices() -> Vec<AccelDeviceSnapshot> {
    const MAX_ACCEL_DEVICES: u64 = 64;
    let dev_root = std::path::Path::new("/dev/accel");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(dev_root, MAX_ACCEL_DEVICES);
    let mut devices = Vec::with_capacity(names.len());
    for name in names {
        if !name.starts_with("accel") {
            continue;
        }
        let dev_path = dev_root.join(&name);
        if !molten_node_host::compute_agent::host_fs::is_device_node_present(&dev_path) {
            continue;
        }
        let sys_dev = std::path::PathBuf::from(format!("/sys/class/accel/{name}/device"));
        let driver_name = molten_node_host::compute_agent::host_fs::read_symlink_basename(&sys_dev.join("driver"))
            .or_else(|| parse_uevent_driver(&sys_dev.join("uevent")));
        devices.push(AccelDeviceSnapshot {
            device_path: format!("/dev/accel/{name}"),
            name,
            driver_name,
        });
    }
    devices
}

fn collect_nvidia_gpus() -> Vec<NvidiaGpuSnapshot> {
    const MAX_NVIDIA_GPUS: u64 = 32;
    const MAX_NVIDIA_INDEX: u32 = 32;
    let proc_gpus = std::path::Path::new("/proc/driver/nvidia/gpus");
    let info_texts: Vec<String> =
        molten_node_host::compute_agent::host_fs::list_dir_names_sorted(proc_gpus, MAX_NVIDIA_GPUS)
            .into_iter()
            .filter_map(|pci_dir| {
                molten_node_host::compute_agent::host_fs::read_bounded_text(
                    &proc_gpus.join(pci_dir).join("information"),
                    8_192,
                )
            })
            .collect();

    let mut gpus = Vec::with_capacity(usize::try_from(MAX_NVIDIA_GPUS).unwrap_or(32));
    for (slot, index) in (0..MAX_NVIDIA_INDEX).enumerate() {
        let dev_path_str = format!("/dev/nvidia{index}");
        if !molten_node_host::compute_agent::host_fs::is_device_node_present(std::path::Path::new(&dev_path_str)) {
            continue;
        }
        gpus.push(NvidiaGpuSnapshot {
            index,
            device_path: dev_path_str,
            information_text: info_texts.get(slot).cloned(),
            vram_total_bytes: None,
        });
    }
    gpus
}

fn collect_infiniband_devices() -> Vec<InfinibandDeviceSnapshot> {
    const MAX_INFINIBAND_DEVICES: u64 = 64;
    let ib_root = std::path::Path::new("/sys/class/infiniband");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(ib_root, MAX_INFINIBAND_DEVICES);
    let mut devices = Vec::with_capacity(names.len());
    for name in names {
        let port_dir = ib_root.join(&name).join("ports/1");
        let state = read_trimmed(&port_dir.join("state"));
        let mtu = read_trimmed(&port_dir.join("active_mtu"))
            .and_then(|raw| raw.split_whitespace().next().and_then(|tok| tok.parse::<u32>().ok()));
        devices.push(InfinibandDeviceSnapshot { name, mtu, state });
    }
    devices
}

fn collect_video_devices() -> Vec<VideoDeviceSnapshot> {
    const MAX_VIDEO_DEVICES: u64 = 64;
    let v4l_root = std::path::Path::new("/sys/class/video4linux");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(v4l_root, MAX_VIDEO_DEVICES);
    let mut devices = Vec::with_capacity(names.len());
    for name in names {
        if !name.starts_with("video") {
            continue;
        }
        let dev_path = std::path::PathBuf::from(format!("/dev/{name}"));
        if !molten_node_host::compute_agent::host_fs::is_device_node_present(&dev_path) {
            continue;
        }
        let label = read_trimmed(&v4l_root.join(&name).join("name")).unwrap_or_else(|| name.clone());
        devices.push(VideoDeviceSnapshot {
            device_path: format!("/dev/{name}"),
            name: label,
        });
    }
    devices
}

fn collect_net_links() -> Vec<NetLinkSnapshot> {
    const MAX_NET_LINKS: u64 = 128;
    let net_root = std::path::Path::new("/sys/class/net");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(net_root, MAX_NET_LINKS);
    let mut links = Vec::with_capacity(names.len());
    for name in names {
        let link_dir = net_root.join(&name);
        let mtu = read_trimmed(&link_dir.join("mtu")).and_then(|s| s.parse::<u32>().ok());
        let operstate = read_trimmed(&link_dir.join("operstate"));
        links.push(NetLinkSnapshot { name, mtu, operstate });
    }
    links
}

fn parse_uevent_driver(path: &std::path::Path) -> Option<String> {
    let text = molten_node_host::compute_agent::host_fs::read_bounded_text(path, 4_096)?;
    for line in text.lines() {
        if let Some(driver) = line.strip_prefix("DRIVER=") {
            let trimmed = driver.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn read_trimmed(path: &std::path::Path) -> Option<String> {
    molten_node_host::compute_agent::host_fs::read_bounded_text(path, 4_096)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_u64(path: &std::path::Path) -> Option<u64> {
    read_trimmed(path).and_then(|s| s.parse::<u64>().ok())
}
