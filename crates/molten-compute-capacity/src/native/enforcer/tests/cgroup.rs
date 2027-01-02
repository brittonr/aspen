use crate::ports::ComputeBackendPort;

#[test]
fn actuator_materializes_slice_v2_and_fails_closed_on_teardown_failure() {
    let probed = super::probed_hybrid_host();
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut actuator = super::super::LiveHostActuator::from_probed(&probed, Some(tmp.path().to_path_buf()), 100);

    // B3: Distinct allocation IDs that sanitize to the same prefix produce distinct cgroup leaves.
    let a_slash = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc/a",
            view_id: "view:tenstorrent-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:tenstorrent-0"),
            quantity: 1,
        }],
        150,
    );
    let a_colon = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc:a",
            view_id: "view:tenstorrent-1",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:tenstorrent-1"),
            quantity: 1,
        }],
        150,
    );
    actuator.activate(&a_slash).expect("activate slash");
    actuator.activate(&a_colon).expect("activate colon");
    let leaf_slash = actuator.active_plan("alloc/a").expect("plan 1").cgroup_name.clone();
    let leaf_colon = actuator.active_plan("alloc:a").expect("plan 2").cgroup_name.clone();
    assert_ne!(leaf_slash, leaf_colon, "BLAKE3 suffix prevents cgroup leaf collision");

    // B2: Blocking teardown (e.g. non-empty cgroup leaf) MUST fail closed and keep lock held!
    let cgroup_dir = actuator
        .active_plan("alloc/a")
        .expect("plan")
        .materialized_cgroup_path
        .clone()
        .expect("cgroup path");
    std::fs::write(cgroup_dir.join("cgroup.procs"), b"9999\n").expect("simulate live proc");

    let rel_err = actuator.release(&a_slash).expect_err("release must fail when teardown fails");
    assert!(rel_err.has_possible_effect);
    assert!(actuator.is_resource_locked("pool:tenstorrent-0"), "lock must remain held");

    // Reaping at expiry must also leave the blocked reservation active & locked while reaping the clean
    // one.
    let reaped = actuator.reap_expired_reservations(150);
    assert_eq!(reaped.len(), 1);
    assert_eq!(reaped[0].allocation_id, "alloc:a");
    assert_eq!(actuator.active_count(), 1);
    assert!(actuator.is_resource_locked("pool:tenstorrent-0"));

    // Once the live process exits (extra file removed), reaping tears down cleanly.
    std::fs::remove_file(cgroup_dir.join("cgroup.procs")).expect("clear proc");
    let reaped2 = actuator.reap_expired_reservations(151);
    assert_eq!(reaped2.len(), 1);
    assert_eq!(reaped2[0].allocation_id, "alloc/a");
    assert_eq!(actuator.active_count(), 0);
    assert!(!actuator.is_resource_locked("pool:tenstorrent-0"));
    assert!(!cgroup_dir.exists());
}

#[test]
fn actuator_uses_arch_appropriate_vulkan_icd_for_apple_silicon_and_bounds_retired_releases() {
    // B4: Apple Silicon G14D on aarch64-linux must use Asahi ICD, never x86_64 radeon ICD.
    let snap = crate::live_probe::HostSysfsSnapshot {
        host_id: String::from("britton-mac-pro"),
        architecture: String::from("aarch64-linux"),
        meminfo: String::from("MemTotal: 196608000 kB\nMemAvailable: 163840000 kB\n"),
        device_tree_compatible: Some(String::from("apple,j180d apple,t6022 apple,arm-platform")),
        drm_cards: vec![crate::live_probe::DrmCardSnapshot {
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
        ..crate::live_probe::HostSysfsSnapshot::default()
    };
    let probed = crate::live_probe::probe_from_snapshot(
        &snap,
        &crate::live_probe::ProbeConfig::new("authority:mac"),
        crate::live_probe::ObservationStamp {
            revision: 1,
            observed_at: 100,
        },
    )
    .expect("mac probe");
    let mut actuator = super::super::LiveHostActuator::from_probed(&probed, None, 100);
    let alloc = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-apple-gpu",
            view_id: "view:apple-gpu-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:apple-gpu-0-memory"),
            quantity: 1024 * 1024 * 1024,
        }],
        200,
    );
    actuator.activate(&alloc).expect("activate apple gpu");
    let icd = actuator
        .active_plan("alloc-apple-gpu")
        .expect("plan")
        .env_vars
        .get("VK_ICD_FILENAMES")
        .expect("asahi icd");
    assert!(icd.contains("asahi_icd.aarch64.json"));
    assert!(!icd.contains("radeon_icd.x86_64.json"));

    // B4: retired_releases is strictly bounded to MAX_ITEMS via FIFO eviction.
    for i in 0..(molten_core::compute_capacity::MAX_ITEMS + 10) {
        let alloc_id = format!("alloc-ret-{i}");
        let a = super::sample_allocation(
            super::AllocationTarget {
                id: &alloc_id,
                view_id: "view:host-cpu-ram",
            },
            vec![molten_core::compute_capacity::Claim {
                pool_id: String::from("pool:host-ram"),
                quantity: 1024,
            }],
            500,
        );
        actuator.activate(&a).expect("activate");
        actuator.release(&a).expect("release");
    }
    assert_eq!(actuator.retired_count(), molten_core::compute_capacity::MAX_ITEMS as u64);
}
