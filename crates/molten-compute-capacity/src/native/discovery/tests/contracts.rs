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

    let snap = hybrid_fleet_snapshot();
    let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:fleet"), 3, 1_700_000_000).expect("probe");
    let json = to_fleet_gres_offer_json(&probed.inventory, 3, 2, 1_700_000_000_123).expect("fleet gres json");
    assert!(json.len() <= MAX_FLEET_OFFER_BYTES);

    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    let root = parsed.as_object().expect("root object");
    let root_keys: std::collections::BTreeSet<&str> = root.keys().map(String::as_str).collect();
    let expected_root: std::collections::BTreeSet<&str> = [
        "schema",
        "host_id",
        "revision",
        "topology_generation",
        "observed_at_ms",
        "accelerators",
        "warm_model_digests",
        "kv_cache_prefixes",
        "peer_links",
    ]
    .into_iter()
    .collect();
    assert_eq!(root_keys, expected_root);
    assert_eq!(parsed["schema"], FLEET_COMPUTE_OFFER_V1_SCHEMA);
    assert_eq!(parsed["host_id"], "fleet-hybrid-node");
    assert_eq!(parsed["revision"], 3);
    assert_eq!(parsed["topology_generation"], 2);
    assert_eq!(parsed["observed_at_ms"], 1_700_000_000_123_u64);

    assert_projected_accelerators_and_links(&parsed);
}

#[test]
fn fleet_gres_offer_validation_fails_closed_on_invalid_bounds() {
    let mut offer = FleetComputeOfferV1 {
        schema: String::from(FLEET_COMPUTE_OFFER_V1_SCHEMA),
        host_id: String::from("node-a"),
        revision: 1,
        topology_generation: 1,
        observed_at_ms: 1_000,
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
    };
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

    offer.accelerators[0].vram_used_mib = 32_768;
    assert!(offer.validate().is_err());
}
