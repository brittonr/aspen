//! Shared host sysfs snapshot fixtures for discovery unit tests.
use super::super::*;
pub(super) const GIB: u64 = 1024 * 1024 * 1024;
pub(super) struct MeminfoGib {
    pub(super) total_gib: u64,
    pub(super) avail_gib: u64,
}
pub(super) fn meminfo_gb(mem: MeminfoGib) -> String {
    format!(
        "MemTotal:       {} kB\nMemFree:        {} kB\nMemAvailable:   {} kB\n",
        mem.total_gib * 1024 * 1024,
        (mem.avail_gib / 2) * 1024 * 1024,
        mem.avail_gib * 1024 * 1024,
    )
}
pub(super) fn britton_desktop_snapshot() -> HostSysfsSnapshot {
    HostSysfsSnapshot {
        host_id: String::from("britton-desktop"),
        architecture: String::from("x86_64-linux"),
        meminfo: meminfo_gb(MeminfoGib {
            total_gib: 64,
            avail_gib: 48,
        }),
        cpuinfo: String::from(
            "processor\t: 0\nmodel name\t: AMD Ryzen 9 9950X3D 16-Core Processor\nflags\t\t: avx512f avx512_bf16\n",
        ),
        cpu_entries: (0..32)
            .map(|id| CpuSysfsEntry {
                cpu_id: id,
                cluster_id: Some(id / 16),
                core_cpus_list: Some(format!("{},{}", id % 16, (id % 16) + 16)),
                cpu_capacity: None,
                max_freq_khz: Some(5_750_000),
                midr_el1: None,
            })
            .collect(),
        has_kfd: true,
        drm_cards: vec![DrmCardSnapshot {
            card_name: String::from("card0"),
            render_node: Some(String::from("/dev/dri/renderD128")),
            vendor_hex: Some(String::from("0x1002")),
            device_hex: Some(String::from("0x13c0")),
            vram_total_bytes: Some(2 * GIB),
            vram_used_bytes: Some(16 * 1024 * 1024),
            gtt_total_bytes: Some(30 * GIB),
            gtt_used_bytes: Some(14 * 1024 * 1024),
            driver_name: Some(String::from("amdgpu")),
            compatible: None,
            kfd_gfx_target: Some(String::from("gfx1036")),
        }],
        drm_connectors: vec![
            (String::from("card0-DP-1"), String::from("connected")),
            (String::from("card0-HDMI-A-1"), String::from("disconnected")),
        ],
        tenstorrent_chips: vec![
            TenstorrentChipSnapshot {
                index: 0,
                device_path: String::from("/dev/tenstorrent/0"),
                vendor_hex: Some(String::from("0x1e52")),
                device_hex: Some(String::from("0xb140")),
                card_type: Some(String::from("p150a")),
            },
            TenstorrentChipSnapshot {
                index: 1,
                device_path: String::from("/dev/tenstorrent/1"),
                vendor_hex: Some(String::from("0x1e52")),
                device_hex: Some(String::from("0xb140")),
                card_type: Some(String::from("p150a")),
            },
        ],
        net_links: vec![
            NetLinkSnapshot {
                name: String::from("br-tbt"),
                mtu: Some(65_520),
                operstate: Some(String::from("up")),
            },
            NetLinkSnapshot {
                name: String::from("enp13s0"),
                mtu: Some(1_500),
                operstate: Some(String::from("up")),
            },
        ],
        ..HostSysfsSnapshot::default()
    }
}

pub(super) fn mac_pro_snapshot() -> HostSysfsSnapshot {
    let mut cpu_entries = Vec::with_capacity(24);
    for id in 0..24_u32 {
        let is_e_core = (0..=3).contains(&id) || (12..=15).contains(&id);
        let cluster_id = match id {
            0..=3 => 0,
            4..=11 => 1,
            12..=15 => 2,
            _ => 3,
        };
        cpu_entries.push(CpuSysfsEntry {
            cpu_id: id,
            cluster_id: Some(cluster_id),
            core_cpus_list: Some(id.to_string()),
            cpu_capacity: Some(if is_e_core { 478 } else { 1024 }),
            max_freq_khz: Some(if is_e_core { 2_424_000 } else { 3_504_000 }),
            midr_el1: None,
        });
    }
    assert_eq!(cpu_entries.len(), 24);
    assert_eq!(cpu_entries[0].cluster_id, Some(0));
    HostSysfsSnapshot {
        host_id: String::from("britton-mac-pro"),
        architecture: String::from("aarch64-linux"),
        meminfo: meminfo_gb(MeminfoGib {
            total_gib: 192,
            avail_gib: 168,
        }),
        cpuinfo: String::from("processor\t: 0\nCPU implementer\t: 0x61\nFeatures\t: fp asimd neon\n"),
        cpu_entries,
        device_tree_compatible: Some(String::from("apple,j180d apple,t6022 apple,arm-platform")),
        drm_cards: vec![DrmCardSnapshot {
            card_name: String::from("card0"),
            render_node: Some(String::from("/dev/dri/renderD128")),
            vendor_hex: None,
            device_hex: None,
            vram_total_bytes: None,
            vram_used_bytes: None,
            gtt_total_bytes: None,
            gtt_used_bytes: None,
            driver_name: Some(String::from("asahi")),
            compatible: Some(String::from("apple,agx-t6022")),
            kfd_gfx_target: None,
        }],
        video_devices: vec![VideoDeviceSnapshot {
            device_path: String::from("/dev/video0"),
            name: String::from("macproavd-dec"),
        }],
        net_links: vec![NetLinkSnapshot {
            name: String::from("end0"),
            mtu: Some(9_000),
            operstate: Some(String::from("up")),
        }],
        ..HostSysfsSnapshot::default()
    }
}

pub(super) fn apple_drm_and_unreadable_ib_snapshot() -> HostSysfsSnapshot {
    HostSysfsSnapshot {
        host_id: "🚀".repeat(100),
        architecture: String::from("aarch64-linux"),
        meminfo: meminfo_gb(MeminfoGib {
            total_gib: 192,
            avail_gib: 160,
        }),
        cpu_entries: (0..256)
            .map(|id| CpuSysfsEntry {
                cpu_id: id,
                cluster_id: Some(0),
                core_cpus_list: Some(id.to_string()),
                cpu_capacity: Some(1024),
                max_freq_khz: Some(3_500_000),
                midr_el1: None,
            })
            .collect(),
        device_tree_compatible: Some(String::from("apple,j180d apple,t6022 apple,arm-platform")),
        drm_cards: vec![
            DrmCardSnapshot {
                card_name: String::from("card0"),
                render_node: None,
                vendor_hex: None,
                device_hex: None,
                vram_total_bytes: None,
                vram_used_bytes: None,
                gtt_total_bytes: None,
                gtt_used_bytes: None,
                driver_name: Some(String::from("apple-drm")),
                compatible: Some(String::from("apple,display-subsystem")),
                kfd_gfx_target: None,
            },
            DrmCardSnapshot {
                card_name: String::from("card1"),
                render_node: Some(String::from("/dev/dri/renderD128")),
                vendor_hex: None,
                device_hex: None,
                vram_total_bytes: None,
                vram_used_bytes: None,
                gtt_total_bytes: None,
                gtt_used_bytes: None,
                driver_name: Some(String::from("asahi")),
                compatible: Some(String::from("apple,agx-t6022")),
                kfd_gfx_target: None,
            },
        ],
        infiniband_devices: vec![InfinibandDeviceSnapshot {
            name: String::from("ib_unreadable"),
            mtu: None,
            state: None,
        }],
        ..HostSysfsSnapshot::default()
    }
}

fn hybrid_drm_cards() -> Vec<DrmCardSnapshot> {
    vec![
        DrmCardSnapshot {
            card_name: String::from("card0"),
            render_node: Some(String::from("/dev/dri/renderD128")),
            vendor_hex: Some(String::from("0x1002")),
            device_hex: Some(String::from("0x1586")),
            vram_total_bytes: Some(4 * GIB),
            vram_used_bytes: Some(GIB),
            gtt_total_bytes: Some(92 * GIB),
            gtt_used_bytes: Some(2 * GIB),
            driver_name: Some(String::from("amdgpu")),
            compatible: None,
            kfd_gfx_target: Some(String::from("gfx1151")),
        },
        DrmCardSnapshot {
            card_name: String::from("card1"),
            render_node: Some(String::from("/dev/dri/renderD129")),
            vendor_hex: None,
            device_hex: None,
            vram_total_bytes: None,
            vram_used_bytes: None,
            gtt_total_bytes: None,
            gtt_used_bytes: None,
            driver_name: Some(String::from("asahi")),
            compatible: Some(String::from("apple,agx-t6022")),
            kfd_gfx_target: None,
        },
    ]
}

pub(super) fn hybrid_fleet_snapshot() -> HostSysfsSnapshot {
    HostSysfsSnapshot {
        host_id: String::from("fleet-hybrid-node"),
        architecture: String::from("aarch64-linux"),
        meminfo: meminfo_gb(MeminfoGib {
            total_gib: 128,
            avail_gib: 96,
        }),
        cpuinfo: String::from("processor\t: 0\nCPU implementer\t: 0x61\n"),
        device_tree_compatible: Some(String::from("apple,t6022 apple,arm-platform")),
        has_kfd: true,
        drm_cards: hybrid_drm_cards(),
        tenstorrent_chips: vec![TenstorrentChipSnapshot {
            index: 0,
            device_path: String::from("/dev/tenstorrent/0"),
            vendor_hex: Some(String::from("0x1e52")),
            device_hex: Some(String::from("0xb140")),
            card_type: Some(String::from("p150a")),
        }],
        accel_devices: vec![AccelDeviceSnapshot {
            name: String::from("accel0"),
            device_path: String::from("/dev/accel/accel0"),
            driver_name: Some(String::from("amdxdna")),
        }],
        nvidia_gpus: vec![
            NvidiaGpuSnapshot {
                index: 0,
                device_path: String::from("/dev/nvidia0"),
                information_text: Some(String::from("Model: NVIDIA GeForce RTX 5080\n")),
                vram_total_bytes: None,
            },
            NvidiaGpuSnapshot {
                index: 1,
                device_path: String::from("/dev/nvidia1"),
                information_text: Some(String::from("Model: NVIDIA GB10 Grace Blackwell\n")),
                vram_total_bytes: Some(128 * GIB),
            },
        ],
        video_devices: vec![VideoDeviceSnapshot {
            device_path: String::from("/dev/video0"),
            name: String::from("apple-avd-decoder"),
        }],
        net_links: vec![
            NetLinkSnapshot {
                name: String::from("br-tbt"),
                mtu: Some(65_520),
                operstate: Some(String::from("up")),
            },
            NetLinkSnapshot {
                name: String::from("enp13s0"),
                mtu: Some(1_500),
                operstate: Some(String::from("up")),
            },
            NetLinkSnapshot {
                name: String::from("docker0"),
                mtu: Some(1_500),
                operstate: Some(String::from("down")),
            },
        ],
        infiniband_devices: vec![InfinibandDeviceSnapshot {
            name: String::from("ib0"),
            mtu: None,
            state: Some(String::from("4: ACTIVE")),
        }],
        ..HostSysfsSnapshot::default()
    }
}
