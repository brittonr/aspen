//! Unit test fixtures and suites for [`super::LiveHostActuator`].

#[path = "tests/booking.rs"]
mod booking;
#[path = "tests/cgroup.rs"]
mod cgroup;

struct AllocationTarget<'a> {
    id: &'a str,
    view_id: &'a str,
}

fn sample_allocation(
    target: AllocationTarget<'_>,
    claims: Vec<molten_core::compute_capacity::Claim>,
    valid_until: u64,
) -> molten_core::compute_capacity::Allocation {
    let AllocationTarget { id, view_id } = target;
    assert!(!id.is_empty());
    assert!(!view_id.is_empty());
    molten_core::compute_capacity::Allocation {
        schema: String::from(molten_core::compute_capacity::RESERVATION_SCHEMA),
        id: String::from(id),
        host_id: String::from("britton-desktop"),
        host_incarnation: String::from("host-inc-1"),
        device_incarnation: String::from("dev-inc-1"),
        offer_revision: 1,
        topology_generation: 1,
        charge_cursor: 1,
        charge_at: 100,
        valid_until,
        authority_ids: vec![String::from("authority:britton-desktop")],
        view_id: String::from(view_id),
        granularity: molten_core::compute_capacity::Granularity::Chip,
        consumer_id: String::from("consumer-alpha"),
        operation_id: format!("op-{id}"),
        attempt_id: format!("att-{id}"),
        owner_generation: 1,
        grant_ref: String::from("grant-1"),
        claims,
        serving_allocation_id: None,
        kind: molten_core::compute_capacity::AllocationKind::Execution,
        status: molten_core::compute_capacity::ReservationStatus::Intent,
        enforcement: molten_core::compute_capacity::EnforcementStrength::LogicalFenceOnly,
        activation_backend_ref: None,
    }
}

fn probed_hybrid_host() -> crate::live_probe::ProbedHostResources {
    let snap = crate::live_probe::HostSysfsSnapshot {
        host_id: String::from("britton-desktop"),
        architecture: String::from("x86_64-linux"),
        meminfo: String::from(
            "MemTotal:       67108864 kB\nMemAvailable:   33554432 kB\nMemFree:        16777216 kB\n",
        ),
        cpuinfo: String::from("processor\t: 0\nmodel name\t: AMD Ryzen 9 9950X3D\nflags\t\t: avx512f\n"),
        has_kfd: true,
        drm_cards: vec![crate::live_probe::DrmCardSnapshot {
            card_name: String::from("card0"),
            render_node: Some(String::from("/dev/dri/renderD128")),
            vendor_hex: Some(String::from("0x1002")),
            device_hex: Some(String::from("0x1586")),
            vram_total_bytes: Some(8 * 1024 * 1024 * 1024),
            vram_used_bytes: Some(0),
            gtt_total_bytes: Some(8 * 1024 * 1024 * 1024),
            gtt_used_bytes: Some(0),
            driver_name: Some(String::from("amdgpu")),
            compatible: None,
            kfd_gfx_target: Some(String::from("gfx1151")),
        }],
        tenstorrent_chips: vec![
            crate::live_probe::TenstorrentChipSnapshot {
                index: 0,
                device_path: String::from("/dev/tenstorrent/0"),
                vendor_hex: Some(String::from("0x1e52")),
                device_hex: Some(String::from("0xb140")),
                card_type: Some(String::from("p150a")),
            },
            crate::live_probe::TenstorrentChipSnapshot {
                index: 1,
                device_path: String::from("/dev/tenstorrent/1"),
                vendor_hex: Some(String::from("0x1e52")),
                device_hex: Some(String::from("0xb140")),
                card_type: Some(String::from("p150a")),
            },
        ],
        nvidia_gpus: vec![crate::live_probe::NvidiaGpuSnapshot {
            index: 0,
            device_path: String::from("/dev/nvidia0"),
            information_text: Some(String::from("Model: \t\t NVIDIA GeForce RTX 5080\n")),
            vram_total_bytes: Some(16 * 1024 * 1024 * 1024),
        }],
        ..crate::live_probe::HostSysfsSnapshot::default()
    };
    let probed = crate::live_probe::probe_from_snapshot(
        &snap,
        &crate::live_probe::ProbeConfig::new("authority:britton-desktop"),
        crate::live_probe::ObservationStamp {
            revision: 1,
            observed_at: 100,
        },
    )
    .expect("probe");
    assert_eq!(probed.inventory.host_id, "britton-desktop");
    assert!(!probed.offer.pools.is_empty());
    probed
}
