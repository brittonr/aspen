use super::*;
use crate::ports::ComputeOfferPort;

const GIB: u64 = 1024 * 1024 * 1024;

fn meminfo_gb(total_gib: u64, avail_gib: u64) -> String {
    format!(
        "MemTotal:       {} kB\nMemFree:        {} kB\nMemAvailable:   {} kB\n",
        total_gib * 1024 * 1024,
        (avail_gib / 2) * 1024 * 1024,
        avail_gib * 1024 * 1024,
    )
}

#[test]
fn live_host_probe_discovers_real_machine_hardware_and_emits_canonical_offer() {
    let mut probe = LiveHostComputeProbe::new(ProbeConfig::new("authority:live-local"), None);
    let offer = probe.next_offer().expect("live probe must succeed").expect("live probe must emit offer");

    // Canonical core and Preserves validation must both pass.
    molten_core::compute_capacity::validate_offer(&offer).expect("core offer validation");
    let projected = crate::canonical::offer(&offer).expect("canonical preserves offer projection");
    let roundtrip_offer = crate::canonical::parse_offer(&projected.value).expect("parse projected offer");
    assert_eq!(roundtrip_offer, offer);

    let inv = probe.last_inventory().expect("inventory recorded").clone();
    assert_eq!(inv.schema, INVENTORY_SCHEMA);
    assert!(inv.cpu.logical_cores >= 1, "must detect live CPUs");
    assert!(inv.memory.total_bytes >= GIB, "must detect live RAM");
    assert!(!inv.interconnects.is_empty(), "must detect live network interfaces");

    // On britton-desktop, real Tenstorrent chips and DRM card are discovered when present.
    if std::path::Path::new("/dev/tenstorrent/0").exists() {
        let tt_count = inv.accelerators.iter().filter(|a| a.kind == AcceleratorKind::TenstorrentBlackhole).count();
        assert!(tt_count >= 1, "must discover live /dev/tenstorrent devices on this host");
    }
    if std::path::Path::new("/sys/class/drm/card0").exists() {
        assert!(!inv.accelerators.is_empty(), "must discover live DRM accelerator");
    }

    // Inventory JSON and Preserves round-trip cleanly.
    let json = inv.to_json_string();
    let parsed_json: serde_json::Value = serde_json::from_str(&json).expect("valid inventory JSON");
    assert_eq!(parsed_json["host_id"], inv.host_id);
    assert_eq!(parsed_json["cpu"]["logical_cores"], inv.cpu.logical_cores);

    let pres = inv.to_preserves().expect("inventory preserves");
    let decoded = HostAcceleratorInventory::from_preserves(&pres.value).expect("inventory roundtrip");
    assert_eq!(decoded, inv);
}

#[test]
fn fleet_profile_britton_desktop_p150a_x2() {
    let snap = HostSysfsSnapshot {
        host_id: String::from("britton-desktop"),
        architecture: String::from("x86_64-linux"),
        meminfo: meminfo_gb(64, 48),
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
    };

    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:britton-desktop"), 1, 1_000)
        .expect("britton-desktop probe");
    assert_eq!(probed.inventory.cpu.architecture, "x86_64-linux");
    assert_eq!(probed.inventory.cpu.logical_cores, 32);
    assert_eq!(probed.inventory.cpu.physical_cores, 16);
    assert_eq!(probed.offer.compatibility.backend.as_deref(), Some("tenstorrent"));
    assert_eq!(probed.offer.compatibility.topology.as_deref(), Some("p150a-x2"));

    let tt: Vec<_> = probed
        .inventory
        .accelerators
        .iter()
        .filter(|a| a.kind == AcceleratorKind::TenstorrentBlackhole)
        .collect();
    assert_eq!(tt.len(), 2);
    assert!(tt.iter().all(|c| c.is_exclusive && c.arch_target.as_deref() == Some("blackhole-p150a")));
    assert!(probed.offer.views.iter().any(|v| v.id == "view:tenstorrent-mesh"));
    assert!(
        probed
            .inventory
            .interconnects
            .iter()
            .any(|l| l.name == "br-tbt" && l.kind == InterconnectKind::Thunderbolt && l.mtu == 65_520)
    );
    assert!(probed.inventory.display_outputs.iter().any(|d| d.connector == "card0-DP-1" && d.is_connected));
    assert!(probed.inventory.hardware_encoders.iter().any(|e| e.kind == HardwareEncoderKind::Vcn));
}

#[test]
fn fleet_profiles_aspen1_and_aspen2_strix_halo_8060s_with_rdma() {
    for host in ["aspen1", "aspen2"] {
        let snap = HostSysfsSnapshot {
            host_id: String::from(host),
            architecture: String::from("x86_64-linux"),
            meminfo: meminfo_gb(128, 112),
            cpuinfo: String::from(
                "processor\t: 0\nmodel name\t: AMD RYZEN AI MAX+ 395 w/ Radeon 8060S\nflags\t\t: avx512f\n",
            ),
            cpu_entries: (0..32)
                .map(|id| CpuSysfsEntry {
                    cpu_id: id,
                    cluster_id: Some(0),
                    core_cpus_list: Some(format!("{},{}", id % 16, (id % 16) + 16)),
                    cpu_capacity: None,
                    max_freq_khz: Some(5_100_000),
                    midr_el1: None,
                })
                .collect(),
            has_kfd: true,
            drm_cards: vec![DrmCardSnapshot {
                card_name: String::from("card0"),
                render_node: Some(String::from("/dev/dri/renderD128")),
                vendor_hex: Some(String::from("0x1002")),
                device_hex: Some(String::from("0x1586")),
                vram_total_bytes: Some(512 * 1024 * 1024),
                vram_used_bytes: Some(64 * 1024 * 1024),
                gtt_total_bytes: Some(96 * GIB),
                gtt_used_bytes: Some(4 * GIB),
                driver_name: Some(String::from("amdgpu")),
                compatible: None,
                kfd_gfx_target: Some(String::from("gfx1151")),
            }],
            net_links: vec![
                NetLinkSnapshot {
                    name: String::from("br-tbt"),
                    mtu: Some(65_520),
                    operstate: Some(String::from("up")),
                },
                NetLinkSnapshot {
                    name: String::from("rdma0"),
                    mtu: Some(4_096),
                    operstate: Some(String::from("up")),
                },
            ],
            infiniband_devices: vec![InfinibandDeviceSnapshot {
                name: String::from("rocep193s0"),
                mtu: Some(4_096),
                state: Some(String::from("4: ACTIVE")),
            }],
            ..HostSysfsSnapshot::default()
        };

        let probed = probe_from_snapshot(&snap, &ProbeConfig::new(format!("authority:{host}")), 1, 2_000)
            .expect("strix halo probe");
        assert_eq!(probed.offer.compatibility.backend.as_deref(), Some("rocm-vulkan"));
        assert_eq!(probed.offer.compatibility.topology.as_deref(), Some("strix-halo-unified"));
        assert!(probed.inventory.accelerators.iter().any(|a| {
            a.kind == AcceleratorKind::AmdRocmVulkanGpu && a.arch_target.as_deref() == Some("gfx1151") && a.has_kfd
        }));
        assert!(probed.inventory.memory.unified_gpu_headroom_bytes > 90 * GIB);
        assert!(probed.inventory.interconnects.iter().any(|l| l.kind == InterconnectKind::Rdma && l.name == "rdma0"));
        assert!(
            probed
                .inventory
                .interconnects
                .iter()
                .any(|l| l.kind == InterconnectKind::Rdma && l.name == "rocep193s0")
        );
    }
}

#[test]
fn fleet_profile_aspen3_strix_halo_xdna2_and_hotplug_rtx5080() {
    let snap = HostSysfsSnapshot {
        host_id: String::from("aspen3"),
        architecture: String::from("x86_64-linux"),
        meminfo: meminfo_gb(128, 104),
        cpuinfo: String::from("processor\t: 0\nmodel name\t: AMD RYZEN AI MAX+ 395 w/ Radeon 8060S\n"),
        has_kfd: true,
        drm_cards: vec![DrmCardSnapshot {
            card_name: String::from("card0"),
            render_node: Some(String::from("/dev/dri/renderD128")),
            vendor_hex: Some(String::from("0x1002")),
            device_hex: Some(String::from("0x1586")),
            vram_total_bytes: Some(512 * 1024 * 1024),
            vram_used_bytes: Some(0),
            gtt_total_bytes: Some(96 * GIB),
            gtt_used_bytes: Some(0),
            driver_name: Some(String::from("amdgpu")),
            compatible: None,
            kfd_gfx_target: Some(String::from("gfx1151")),
        }],
        accel_devices: vec![AccelDeviceSnapshot {
            name: String::from("accel0"),
            device_path: String::from("/dev/accel/accel0"),
            driver_name: Some(String::from("amdxdna")),
        }],
        nvidia_gpus: vec![NvidiaGpuSnapshot {
            index: 0,
            device_path: String::from("/dev/nvidia0"),
            information_text: Some(String::from(
                "Model: \t\t NVIDIA GeForce RTX 5080\nIRQ:   \t\t 142\nGPU UUID: \t GPU-1234\n",
            )),
            vram_total_bytes: None,
        }],
        net_links: vec![NetLinkSnapshot {
            name: String::from("br-tbt"),
            mtu: Some(65_520),
            operstate: Some(String::from("up")),
        }],
        ..HostSysfsSnapshot::default()
    };

    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:aspen3"), 1, 3_000).expect("aspen3 probe");
    assert_eq!(probed.offer.compatibility.backend.as_deref(), Some("rocm-cuda-hybrid"));
    assert_eq!(probed.offer.compatibility.topology.as_deref(), Some("strix-halo-xdna2-egpu"));

    assert!(probed.inventory.accelerators.iter().any(|a| a.kind == AcceleratorKind::AmdRocmVulkanGpu));
    assert!(
        probed
            .inventory
            .accelerators
            .iter()
            .any(|a| a.kind == AcceleratorKind::AmdXdna2Npu && a.device_path == "/dev/accel/accel0")
    );
    assert!(probed.inventory.accelerators.iter().any(|a| {
        a.kind == AcceleratorKind::NvidiaEgpu
            && a.is_hotplug
            && a.model.contains("RTX 5080")
            && a.vram_total_bytes == 16 * GIB
    }));
    assert!(probed.inventory.hardware_encoders.iter().any(|e| e.kind == HardwareEncoderKind::Vcn));
    assert!(probed.inventory.hardware_encoders.iter().any(|e| e.kind == HardwareEncoderKind::Nvenc));
}

#[test]
fn fleet_profile_britton_mac_pro_m2_ultra_pe_banks_amx_g14d_and_avd() {
    let mut cpu_entries = Vec::new();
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

    let snap = HostSysfsSnapshot {
        host_id: String::from("britton-mac-pro"),
        architecture: String::from("aarch64-linux"),
        meminfo: meminfo_gb(192, 168),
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
    };

    let probed =
        probe_from_snapshot(&snap, &ProbeConfig::new("authority:britton-mac-pro"), 1, 4_000).expect("mac pro probe");
    assert_eq!(probed.inventory.cpu.architecture, "aarch64-linux");
    assert_eq!(probed.inventory.cpu.logical_cores, 24);
    assert_eq!(probed.inventory.cpu.model_name, "Apple M2 Ultra");
    assert!(probed.inventory.cpu.has_amx, "Apple Silicon AMX must be detected");

    // Verify exact P-core / E-core bank split: 0-3 E, 4-11 P, 12-15 E, 16-23 P.
    assert_eq!(probed.inventory.cpu.banks.len(), 4);
    assert_eq!(probed.inventory.cpu.banks[0].kind, CpuCoreKind::Efficiency);
    assert_eq!(probed.inventory.cpu.banks[0].cpu_ids, vec![0, 1, 2, 3]);
    assert_eq!(probed.inventory.cpu.banks[1].kind, CpuCoreKind::Performance);
    assert_eq!(probed.inventory.cpu.banks[1].cpu_ids, vec![4, 5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(probed.inventory.cpu.banks[2].kind, CpuCoreKind::Efficiency);
    assert_eq!(probed.inventory.cpu.banks[2].cpu_ids, vec![12, 13, 14, 15]);
    assert_eq!(probed.inventory.cpu.banks[3].kind, CpuCoreKind::Performance);
    assert_eq!(probed.inventory.cpu.banks[3].cpu_ids, vec![16, 17, 18, 19, 20, 21, 22, 23]);

    assert_eq!(probed.offer.compatibility.backend.as_deref(), Some("apple-g14d"));
    assert_eq!(probed.offer.compatibility.topology.as_deref(), Some("m2-ultra-pe-banks"));
    assert!(probed.inventory.accelerators.iter().any(|a| {
        a.kind == AcceleratorKind::AppleG14dGpu && a.render_node.as_deref() == Some("/dev/dri/renderD128")
    }));
    assert!(
        probed
            .inventory
            .hardware_encoders
            .iter()
            .any(|e| e.kind == HardwareEncoderKind::Avd && e.device_path == "/dev/video0")
    );
    assert!(
        probed
            .inventory
            .interconnects
            .iter()
            .any(|l| l.name == "end0" && l.kind == InterconnectKind::Ethernet && l.mtu == 9_000)
    );
}

#[test]
fn probe_fails_closed_on_zero_meminfo_and_does_not_misclassify_apple_drm_or_unreadable_ib() {
    // 1. Missing/zero MemTotal MUST fail closed instead of fabricating 1 GiB RAM.
    let zero_mem = HostSysfsSnapshot {
        host_id: String::from("bad-host"),
        architecture: String::from("x86_64-linux"),
        meminfo: String::from("MemTotal: 0 kB\n"),
        ..HostSysfsSnapshot::default()
    };
    assert!(probe_from_snapshot(&zero_mem, &ProbeConfig::new("authority:bad"), 1, 100).is_err());

    // 2. Asahi apple-drm display controller card must NOT be misclassified as a second GPU, unreadable
    //    InfiniBand device must report unknown/down/0 MTU (never fabricated up/4096), 256-CPU bank must
    //    round-trip Preserves, and multibyte host_id must stay <= MAX_TEXT bytes.
    let snap = HostSysfsSnapshot {
        host_id: "🚀".repeat(100), // 400 bytes -> truncated to <= 256 bytes cleanly
        architecture: String::from("aarch64-linux"),
        meminfo: meminfo_gb(192, 160),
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
    };

    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:mac"), 1, 500).expect("probe");
    assert!(probed.inventory.host_id.len() <= molten_core::compute_capacity::MAX_TEXT);
    assert_eq!(
        probed.inventory.accelerators.len(),
        1,
        "apple-drm display card must not be misclassified as a second GPU"
    );
    assert_eq!(probed.inventory.accelerators[0].kind, AcceleratorKind::AppleG14dGpu);

    let ib = probed.inventory.interconnects.iter().find(|l| l.name == "ib_unreadable").expect("ib link");
    assert_eq!(ib.operstate, "unknown");
    assert!(!ib.is_up);
    assert_eq!(ib.mtu, 0);

    // 256-CPU bank must round-trip cleanly through Preserves.
    let pres = probed.inventory.to_preserves().expect("encode 256 cpus");
    let decoded = HostAcceleratorInventory::from_preserves(&pres.value).expect("decode 256 cpus");
    assert_eq!(decoded.cpu.banks[0].cpu_ids.len(), 256);
}
