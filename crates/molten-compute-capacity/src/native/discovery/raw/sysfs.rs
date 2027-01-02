//! Bounded sysfs/devfs/procfs hardware collectors for [`super::HostSysfsSnapshot`].

/// Collect a live, bounded, symlink-safe [`super::HostSysfsSnapshot`] from the real running host
/// OS.
#[must_use]
pub fn collect_live_host_snapshot(host_id_override: Option<&str>) -> super::HostSysfsSnapshot {
    collect_live_host_snapshot_with_work_root(host_id_override, None)
}

/// Collect a live, bounded, symlink-safe [`super::HostSysfsSnapshot`] using an optional compute
/// work root path for `statvfs` storage headroom probing.
#[must_use]
pub fn collect_live_host_snapshot_with_work_root(
    host_id_override: Option<&str>,
    work_root: Option<&std::path::Path>,
) -> super::HostSysfsSnapshot {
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
    let has_kfd = molten_node_host::compute_agent::host_fs::is_device_path_present(std::path::Path::new("/dev/kfd"));
    let cpu_entries = collect_cpu_entries();
    let (drm_cards, drm_connectors) = collect_drm_entries();
    let free_storage_mib = collect_free_storage_mib(work_root);
    let is_cgroup_v2_delegated = molten_node_host::compute_agent::host_fs::is_cgroup_v2_delegated();
    debug_assert!(!host_id.is_empty());
    debug_assert!(!architecture.is_empty());

    super::HostSysfsSnapshot {
        host_id,
        architecture,
        meminfo,
        cpuinfo,
        cpu_entries,
        device_tree_compatible,
        has_kfd,
        drm_cards,
        drm_connectors,
        tenstorrent_chips: super::probes::collect_tenstorrent_chips(),
        accel_devices: super::probes::collect_accel_devices(),
        nvidia_gpus: super::probes::collect_nvidia_gpus(),
        video_devices: super::probes::collect_video_devices(),
        net_links: super::probes::collect_net_links(),
        infiniband_devices: super::probes::collect_infiniband_devices(),
        free_storage_mib,
        cgroup_v2_delegated: is_cgroup_v2_delegated,
    }
}

fn collect_free_storage_mib(work_root: Option<&std::path::Path>) -> Option<u64> {
    if let Some(root) = work_root {
        return molten_node_host::compute_agent::host_fs::free_storage_mib(root);
    }
    for candidate in [
        std::path::Path::new("/var/lib/molten"),
        std::path::Path::new("/tmp"),
        std::path::Path::new("/"),
    ] {
        if let Some(mib) = molten_node_host::compute_agent::host_fs::free_storage_mib(candidate) {
            return Some(mib);
        }
    }
    None
}

fn collect_cpu_entries() -> Vec<super::CpuSysfsEntry> {
    let cpu_root = std::path::Path::new("/sys/devices/system/cpu");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_with_prefix_sorted(
        cpu_root,
        "cpu",
        super::MAX_SCANNED_CPUS as u64,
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
        entries.push(super::CpuSysfsEntry {
            cpu_id,
            cluster_id,
            core_cpus_list,
            cpu_capacity,
            max_freq_khz,
            midr_el1,
        });
    }
    entries.sort_by_key(|entry| entry.cpu_id);
    debug_assert!(entries.len() <= super::MAX_SCANNED_CPUS);
    debug_assert!(entries.windows(2).all(|w| w[0].cpu_id <= w[1].cpu_id));
    entries
}

fn collect_drm_entries() -> (Vec<super::DrmCardSnapshot>, Vec<(String, String)>) {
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
                cards.push(super::DrmCardSnapshot {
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
                let status = read_connector_status(drm_root, &name);
                connectors.push((name, status));
            }
        }
    }
    debug_assert!(cards.len() <= 128);
    debug_assert!(connectors.len() <= 128);
    (cards, connectors)
}

fn collect_kfd_gfx_targets_by_minor() -> std::collections::BTreeMap<u32, String> {
    const MAX_KFD_NODES: u64 = 64;
    let nodes_root = std::path::Path::new("/sys/class/kfd/kfd/topology/nodes");
    let targets: std::collections::BTreeMap<u32, String> =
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
            .collect();
    debug_assert!((targets.len() as u64) <= MAX_KFD_NODES);
    debug_assert!(targets.values().all(|target| target.starts_with("gfx")));
    targets
}

pub(super) fn parse_uevent_driver(path: &std::path::Path) -> Option<String> {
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

fn read_connector_status(drm_root: &std::path::Path, name: &str) -> String {
    read_trimmed(&drm_root.join(name).join("status")).unwrap_or_else(|| String::from("unknown"))
}

pub(super) fn read_trimmed(path: &std::path::Path) -> Option<String> {
    molten_node_host::compute_agent::host_fs::read_bounded_text(path, 4_096)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_u64(path: &std::path::Path) -> Option<u64> {
    read_trimmed(path).and_then(|s| s.parse::<u64>().ok())
}
