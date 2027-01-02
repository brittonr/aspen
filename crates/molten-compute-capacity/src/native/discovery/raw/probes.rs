//! Accelerator, video, network, and InfiniBand sysfs/devfs collectors.

pub(super) fn collect_tenstorrent_chips() -> Vec<super::TenstorrentChipSnapshot> {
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
        if !molten_node_host::compute_agent::host_fs::is_device_path_present(&dev_path) {
            continue;
        }
        let sys_dir = std::path::PathBuf::from(format!("/sys/class/tenstorrent/tenstorrent!{index}"));
        chips.push(super::TenstorrentChipSnapshot {
            index,
            device_path: format!("/dev/tenstorrent/{index}"),
            vendor_hex: super::sysfs::read_trimmed(&sys_dir.join("device/vendor")),
            device_hex: super::sysfs::read_trimmed(&sys_dir.join("device/device")),
            card_type: super::sysfs::read_trimmed(&sys_dir.join("tt_card_type")),
        });
    }
    chips.sort_by_key(|chip| chip.index);
    debug_assert!((chips.len() as u64) <= MAX_TENSTORRENT_CHIPS);
    debug_assert!(chips.windows(2).all(|w| w[0].index <= w[1].index));
    chips
}

pub(super) fn collect_accel_devices() -> Vec<super::AccelDeviceSnapshot> {
    const MAX_ACCEL_DEVICES: u64 = 64;
    let dev_root = std::path::Path::new("/dev/accel");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(dev_root, MAX_ACCEL_DEVICES);
    let mut devices = Vec::with_capacity(names.len());
    for name in names {
        if !name.starts_with("accel") {
            continue;
        }
        let dev_path = dev_root.join(&name);
        if !molten_node_host::compute_agent::host_fs::is_device_path_present(&dev_path) {
            continue;
        }
        let sys_dev = std::path::PathBuf::from(format!("/sys/class/accel/{name}/device"));
        let driver_name = molten_node_host::compute_agent::host_fs::read_symlink_basename(&sys_dev.join("driver"))
            .or_else(|| super::sysfs::parse_uevent_driver(&sys_dev.join("uevent")));
        devices.push(super::AccelDeviceSnapshot {
            device_path: format!("/dev/accel/{name}"),
            name,
            driver_name,
        });
    }
    debug_assert!((devices.len() as u64) <= MAX_ACCEL_DEVICES);
    debug_assert!(devices.iter().all(|dev| dev.name.starts_with("accel")));
    devices
}

pub(super) fn collect_nvidia_gpus() -> Vec<super::NvidiaGpuSnapshot> {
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
        if !molten_node_host::compute_agent::host_fs::is_device_path_present(std::path::Path::new(&dev_path_str)) {
            continue;
        }
        gpus.push(super::NvidiaGpuSnapshot {
            index,
            device_path: dev_path_str,
            information_text: info_texts.get(slot).cloned(),
            vram_total_bytes: None,
        });
    }
    debug_assert!((gpus.len() as u64) <= MAX_NVIDIA_GPUS);
    debug_assert!(gpus.iter().all(|gpu| gpu.index < MAX_NVIDIA_INDEX));
    gpus
}

pub(super) fn collect_infiniband_devices() -> Vec<super::InfinibandDeviceSnapshot> {
    const MAX_INFINIBAND_DEVICES: u64 = 64;
    let ib_root = std::path::Path::new("/sys/class/infiniband");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(ib_root, MAX_INFINIBAND_DEVICES);
    let mut devices = Vec::with_capacity(names.len());
    for name in names {
        let port_dir = ib_root.join(&name).join("ports/1");
        let state = super::sysfs::read_trimmed(&port_dir.join("state"));
        let mtu = super::sysfs::read_trimmed(&port_dir.join("active_mtu"))
            .and_then(|raw| raw.split_whitespace().next().and_then(|tok| tok.parse::<u32>().ok()));
        devices.push(super::InfinibandDeviceSnapshot { name, mtu, state });
    }
    devices
}

pub(super) fn collect_video_devices() -> Vec<super::VideoDeviceSnapshot> {
    const MAX_VIDEO_DEVICES: u64 = 64;
    let v4l_root = std::path::Path::new("/sys/class/video4linux");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(v4l_root, MAX_VIDEO_DEVICES);
    let mut devices = Vec::with_capacity(names.len());
    for name in names {
        if !name.starts_with("video") {
            continue;
        }
        let dev_path = std::path::PathBuf::from(format!("/dev/{name}"));
        if !molten_node_host::compute_agent::host_fs::is_device_path_present(&dev_path) {
            continue;
        }
        let label = super::sysfs::read_trimmed(&v4l_root.join(&name).join("name")).unwrap_or_else(|| name.clone());
        devices.push(super::VideoDeviceSnapshot {
            device_path: format!("/dev/{name}"),
            name: label,
        });
    }
    debug_assert!((devices.len() as u64) <= MAX_VIDEO_DEVICES);
    debug_assert!(devices.iter().all(|dev| dev.device_path.starts_with("/dev/video")));
    devices
}

pub(super) fn collect_net_links() -> Vec<super::NetLinkSnapshot> {
    const MAX_NET_LINKS: u64 = 128;
    let net_root = std::path::Path::new("/sys/class/net");
    let names = molten_node_host::compute_agent::host_fs::list_dir_names_sorted(net_root, MAX_NET_LINKS);
    let mut links = Vec::with_capacity(names.len());
    for name in names {
        let link_dir = net_root.join(&name);
        let mtu = super::sysfs::read_trimmed(&link_dir.join("mtu")).and_then(|s| s.parse::<u32>().ok());
        let operstate = super::sysfs::read_trimmed(&link_dir.join("operstate"));
        links.push(super::NetLinkSnapshot { name, mtu, operstate });
    }
    links
}
