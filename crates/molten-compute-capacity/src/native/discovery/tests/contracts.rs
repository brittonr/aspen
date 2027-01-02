//! Fleet GRES projection schema and validation tests.

use super::super::*;
use super::fixtures::*;

fn assert_wire_enum_tags() {
    assert_eq!(FleetAcceleratorKind::AmdRocmGpu.as_str(), "amd_rocm_gpu");
    assert_eq!(FleetAcceleratorKind::NvidiaCudaGpu.as_str(), "nvidia_cuda_gpu");
    assert_eq!(FleetAcceleratorKind::TenstorrentBlackhole.as_str(), "tenstorrent_blackhole");
    assert_eq!(FleetAcceleratorKind::AmdXdnaNpu.as_str(), "amd_xdna_npu");
    assert_eq!(FleetAcceleratorKind::AppleG14dGpu.as_str(), "apple_g14d_gpu");
    assert_eq!(FleetAcceleratorKind::AppleAmx.as_str(), "apple_amx");
    assert_eq!(FleetAcceleratorKind::NvidiaGb10.as_str(), "nvidia_gb10");
    assert_eq!(FleetAcceleratorKind::AvdMediaEncoder.as_str(), "avd_media_encoder");
    assert_eq!(FleetHotplugState::Attached.as_str(), "attached");
    assert_eq!(FleetHotplugState::Detaching.as_str(), "detaching");
    assert_eq!(FleetHotplugState::Detached.as_str(), "detached");
    assert_eq!(FleetHotplugState::Faulted.as_str(), "faulted");
    assert_eq!(FleetInterconnectKind::Thunderbolt.as_str(), "thunderbolt");
    assert_eq!(FleetInterconnectKind::Rdma.as_str(), "rdma");
    assert_eq!(FleetInterconnectKind::RoceV2.as_str(), "roce_v2");
    assert_eq!(FleetInterconnectKind::InfiniBand.as_str(), "infini_band");
    assert_eq!(FleetInterconnectKind::Ethernet.as_str(), "ethernet");
}

fn assert_projected_accelerators_and_links(parsed: &serde_json::Value) {
    let accels = parsed["accelerators"].as_array().expect("accelerators array");
    let kinds: std::collections::BTreeSet<&str> = accels.iter().filter_map(|a| a["kind"].as_str()).collect();
    for expected in [
        "amd_rocm_gpu",
        "apple_g14d_gpu",
        "tenstorrent_blackhole",
        "amd_xdna_npu",
        "nvidia_cuda_gpu",
        "nvidia_gb10",
        "apple_amx",
        "avd_media_encoder",
    ] {
        assert!(kinds.contains(expected));
    }

    let allowed_accel_keys: std::collections::BTreeSet<&str> = [
        "device_id",
        "kind",
        "label",
        "vram_total_mib",
        "vram_used_mib",
        "compute_util_permille",
        "unified_memory_pool",
        "hotplug_state",
        "generation_epoch",
    ]
    .into_iter()
    .collect();
    for accel in accels {
        let obj = accel.as_object().expect("accel object");
        for key in obj.keys() {
            assert!(allowed_accel_keys.contains(key.as_str()), "unexpected accelerator key: {key}");
        }
        assert_eq!(accel["hotplug_state"], "attached");
        assert_eq!(accel["generation_epoch"], 2);
    }

    let links = parsed["peer_links"].as_array().expect("peer_links array");
    assert_eq!(links.len(), 3);
    let expected_link_keys: std::collections::BTreeSet<&str> =
        ["peer_host", "transport", "mtu_bytes", "bandwidth_gbps", "healthy"].into_iter().collect();
    for link in links {
        let obj = link.as_object().expect("link object");
        let actual: std::collections::BTreeSet<&str> = obj.keys().map(String::as_str).collect();
        assert_eq!(actual, expected_link_keys);
        let mtu = link["mtu_bytes"].as_u64().expect("mtu_bytes");
        assert!((576..=65_535).contains(&mtu));
        let bw = link["bandwidth_gbps"].as_u64().expect("bandwidth_gbps");
        assert!((1..=10_000).contains(&bw));
        assert_ne!(link["peer_host"], parsed["host_id"]);
    }
}

#[test]
fn fleet_gres_projection_matches_kiln_strict_schema_across_hardware_profiles() {
    assert_wire_enum_tags();

    let mut snap = hybrid_fleet_snapshot();
    snap.free_storage_mib = Some(123_456);
    snap.cgroup_v2_delegated = true;
    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:fleet"), ObservationStamp {
        revision: 3,
        observed_at: 1_700_000_000,
    })
    .expect("probe");
    assert_eq!(probed.inventory.free_storage_mib, 123_456);
    assert!(probed.inventory.cgroup_v2_delegated);
    let pres = probed.inventory.to_preserves().expect("encode preserves");
    let decoded = HostAcceleratorInventory::from_preserves(&pres.value).expect("decode preserves");
    assert_eq!(decoded.free_storage_mib, 123_456);
    assert!(decoded.cgroup_v2_delegated);

    let deductions = molten_node_host::compute_agent::ReservationDeductions {
        reserved_cpu_cores: 2,
        reserved_memory_mib: 1_024,
    };
    let json = to_fleet_gres_offer_json(&probed.inventory, &probed.offer.views, deductions, FleetGresOfferEpoch {
        revision: 3,
        topology_generation: 2,
        observed_at_ms: 1_700_000_000_123,
    })
    .expect("fleet gres json");
    assert!(json.len() <= MAX_FLEET_OFFER_BYTES);

    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_fleet_offer_root_fields(&parsed, &probed.inventory, deductions);

    let views = parsed["views"].as_array().expect("views array");
    assert_fleet_offer_views(views);
    assert_projected_accelerators_and_links(&parsed);
}

fn assert_fleet_offer_root_fields(
    parsed: &serde_json::Value,
    inventory: &HostAcceleratorInventory,
    deductions: molten_node_host::compute_agent::ReservationDeductions,
) {
    let root = parsed.as_object().expect("root object");
    let root_keys: std::collections::BTreeSet<&str> = root.keys().map(String::as_str).collect();
    let expected_root: std::collections::BTreeSet<&str> = [
        "schema",
        "host_id",
        "revision",
        "topology_generation",
        "observed_at_ms",
        "free_cpu_cores",
        "free_memory_mib",
        "total_memory_mib",
        "free_storage_mib",
        "cgroup_v2_delegated",
        "accelerators",
        "warm_model_digests",
        "kv_cache_prefixes",
        "peer_links",
        "views",
    ]
    .into_iter()
    .collect();
    assert_eq!(root_keys, expected_root);
    assert_eq!(parsed["schema"], FLEET_COMPUTE_OFFER_V1_SCHEMA);
    assert_eq!(parsed["host_id"], "fleet-hybrid-node");
    assert_eq!(parsed["revision"], 3);
    assert_eq!(parsed["topology_generation"], 2);
    assert_eq!(parsed["observed_at_ms"], 1_700_000_000_123_u64);
    assert_eq!(
        parsed["free_cpu_cores"],
        u64::from(inventory.cpu.logical_cores.saturating_sub(deductions.reserved_cpu_cores))
    );
    let mib_bytes: u64 = 1_024 * 1_024;
    let expected_total_mib = inventory.memory.total_bytes.checked_div(mib_bytes).expect("non-zero MiB divisor");
    let expected_base_free_mib = inventory
        .memory
        .available_bytes
        .checked_div(mib_bytes)
        .expect("non-zero MiB divisor")
        .min(expected_total_mib);
    assert_eq!(parsed["total_memory_mib"], expected_total_mib);
    assert_eq!(parsed["free_memory_mib"], expected_base_free_mib.saturating_sub(deductions.reserved_memory_mib));
    assert_eq!(parsed["free_storage_mib"], 123_456);
    assert_eq!(parsed["cgroup_v2_delegated"], true);
}

fn assert_fleet_offer_views(views: &[serde_json::Value]) {
    assert!(!views.is_empty());
    assert!(views.iter().any(|v| v["id"] == "view:host-cpu-ram" && v["granularity"] == "partition"));
    let expected_view_keys: std::collections::BTreeSet<&str> =
        ["id", "granularity", "backing_pools", "is_grouping_enforced"].into_iter().collect();
    for view in views {
        let obj = view.as_object().expect("view object");
        let actual: std::collections::BTreeSet<&str> = obj.keys().map(String::as_str).collect();
        assert_eq!(actual, expected_view_keys);
        assert!(!view["backing_pools"].as_array().expect("backing_pools").is_empty());
    }
}

fn sample_fleet_resource_offer() -> FleetResourceOfferV1 {
    FleetResourceOfferV1 {
        schema: String::from(FLEET_COMPUTE_OFFER_V1_SCHEMA),
        host_id: String::from("node-a"),
        revision: 1,
        topology_generation: 1,
        observed_at_ms: 1_000,
        free_cpu_cores: 16,
        free_memory_mib: 32_768,
        total_memory_mib: 65_536,
        free_storage_mib: 100_000,
        cgroup_v2_delegated: true,
        accelerators: vec![FleetAcceleratorGresDescriptor {
            device_id: String::from("gpu-0"),
            kind: FleetAcceleratorKind::AmdRocmGpu,
            label: None,
            vram_total_mib: 16_384,
            vram_used_mib: 1_024,
            compute_util_permille: 250,
            unified_memory_pool: true,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: 1,
        }],
        warm_model_digests: std::collections::BTreeSet::from([format!("blake3:{}", "a".repeat(64))]),
        kv_cache_prefixes: std::collections::BTreeSet::from([String::from("prefix-v1")]),
        peer_links: vec![FleetInterconnectLink {
            peer_host: String::from("iface:br-tbt"),
            transport: FleetInterconnectKind::Thunderbolt,
            mtu_bytes: 65_520,
            bandwidth_gbps: 40,
            healthy: true,
        }],
        views: vec![FleetResourceViewSummary {
            id: String::from("view:host-cpu-ram"),
            granularity: String::from("partition"),
            backing_pools: vec![String::from("pool:host-ram")],
            is_grouping_enforced: true,
        }],
    }
}

#[test]
fn fleet_gres_offer_validation_fails_closed_on_invalid_bounds() {
    let mut offer = sample_fleet_resource_offer();
    let bytes = offer.to_bounded_json_bytes().expect("valid offer");
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert!(parsed["accelerators"][0].get("label").is_none());

    let mut bad = offer.clone();
    bad.revision = 0;
    assert!(bad.validate().is_err());

    let mut bad_peer = offer.clone();
    bad_peer.peer_links[0].peer_host = String::from("node-a");
    assert!(bad_peer.validate().is_err());

    let mut bad_digest = offer.clone();
    bad_digest.warm_model_digests.insert(String::from("not-hex"));
    assert!(bad_digest.validate().is_err());

    let mut bad_free_mem = offer.clone();
    bad_free_mem.free_memory_mib = bad_free_mem.total_memory_mib + 1;
    assert!(bad_free_mem.validate().is_err());

    let mut bad_total_mem = offer.clone();
    bad_total_mem.total_memory_mib = MAX_FLEET_VRAM_MIB + 1;
    assert!(bad_total_mem.validate().is_err());

    let mut bad_granularity = offer.clone();
    bad_granularity.views[0].granularity = String::from("bogus");
    assert!(bad_granularity.validate().is_err());

    let mut bad_empty_pools = offer.clone();
    bad_empty_pools.views[0].backing_pools.clear();
    assert!(bad_empty_pools.validate().is_err());

    let mut bad_dup_view = offer.clone();
    bad_dup_view.views.push(bad_dup_view.views[0].clone());
    assert!(bad_dup_view.validate().is_err());

    let mut bad_too_many_views = offer.clone();
    bad_too_many_views.views = (0..=MAX_FLEET_ACCELERATORS)
        .map(|idx| FleetResourceViewSummary {
            id: format!("view:v-{idx}"),
            granularity: String::from("chip"),
            backing_pools: vec![format!("pool:p-{idx}")],
            is_grouping_enforced: true,
        })
        .collect();
    assert!(bad_too_many_views.validate().is_err());

    offer.accelerators[0].vram_used_mib = 32_768;
    assert!(offer.validate().is_err());
}
