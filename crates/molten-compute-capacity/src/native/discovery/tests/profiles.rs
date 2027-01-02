//! Cross-architecture fleet profile and fail-closed hardware discovery tests.

use super::super::*;
use super::fixtures::*;

#[test]
fn fleet_profile_britton_desktop_p150a_x2() {
    let snap = britton_desktop_snapshot();
    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:britton-desktop"), ObservationStamp {
        revision: 1,
        observed_at: 1_000,
    })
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
fn fleet_aspen1_and_aspen2_strix_halo_8060s_with_rdma() {
    for host in ["aspen1", "aspen2"] {
        let snap = HostSysfsSnapshot {
            host_id: String::from(host),
            architecture: String::from("x86_64-linux"),
            meminfo: meminfo_gb(MeminfoGib {
                total_gib: 128,
                avail_gib: 112,
            }),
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

        let probed = probe_from_snapshot(&snap, &ProbeConfig::new(format!("authority:{host}")), ObservationStamp {
            revision: 1,
            observed_at: 2_000,
        })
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
        meminfo: meminfo_gb(MeminfoGib {
            total_gib: 128,
            avail_gib: 104,
        }),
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

    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:aspen3"), ObservationStamp {
        revision: 1,
        observed_at: 3_000,
    })
    .expect("aspen3 probe");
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
    let snap = mac_pro_snapshot();
    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:britton-mac-pro"), ObservationStamp {
        revision: 1,
        observed_at: 4_000,
    })
    .expect("mac pro probe");
    assert_eq!(probed.inventory.cpu.architecture, "aarch64-linux");
    assert_eq!(probed.inventory.cpu.logical_cores, 24);
    assert_eq!(probed.inventory.cpu.model_name, "Apple M2 Ultra");
    assert!(probed.inventory.cpu.has_amx, "Apple Silicon AMX must be detected");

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
    let zero_mem = HostSysfsSnapshot {
        host_id: String::from("bad-host"),
        architecture: String::from("x86_64-linux"),
        meminfo: String::from("MemTotal: 0 kB\n"),
        ..HostSysfsSnapshot::default()
    };
    assert!(
        probe_from_snapshot(&zero_mem, &ProbeConfig::new("authority:bad"), ObservationStamp {
            revision: 1,
            observed_at: 100
        },)
        .is_err()
    );

    let snap = apple_drm_and_unreadable_ib_snapshot();
    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:mac"), ObservationStamp {
        revision: 1,
        observed_at: 500,
    })
    .expect("probe");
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

    let pres = probed.inventory.to_preserves().expect("encode 256 cpus");
    let decoded = HostAcceleratorInventory::from_preserves(&pres.value).expect("decode 256 cpus");
    assert_eq!(decoded.cpu.banks[0].cpu_ids.len(), 256);
}
