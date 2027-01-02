mod contracts;
mod fixtures;
mod profiles;

use self::fixtures::*;
use super::*;
use crate::ports::ComputeOfferPort;

#[test]
fn live_host_probe_discovers_real_machine_hardware_and_emits_canonical_offer() {
    let mut probe = LiveHostHardwareProbe::new(ProbeConfig::new("authority:live-local"), None);
    let offer = probe.next_offer().expect("live probe must succeed").expect("live probe must emit offer");

    molten_core::compute_capacity::validate_offer(&offer).expect("core offer validation");
    let projected = crate::canonical::offer(&offer).expect("canonical preserves offer projection");
    let roundtrip_offer = crate::canonical::parse_offer(&projected.value).expect("parse projected offer");
    assert_eq!(roundtrip_offer, offer);

    let inv = probe.last_inventory().expect("inventory recorded").clone();
    assert_eq!(inv.schema, INVENTORY_SCHEMA);
    assert!(inv.cpu.logical_cores >= 1, "must detect live CPUs");
    assert!(inv.memory.total_bytes >= GIB, "must detect live RAM");
    assert!(!inv.interconnects.is_empty(), "must detect live network interfaces");

    if std::path::Path::new("/dev/tenstorrent/0").exists() {
        let tt_count = inv.accelerators.iter().filter(|a| a.kind == AcceleratorKind::TenstorrentBlackhole).count();
        assert!(tt_count >= 1, "must discover live /dev/tenstorrent devices on this host");
    }
    if std::path::Path::new("/sys/class/drm/card0").exists() {
        assert!(!inv.accelerators.is_empty(), "must discover live DRM accelerator");
    }

    let json = inv.to_json_string();
    let parsed_json: serde_json::Value = serde_json::from_str(&json).expect("valid inventory JSON");
    assert_eq!(parsed_json["host_id"], inv.host_id);
    assert_eq!(parsed_json["cpu"]["logical_cores"], inv.cpu.logical_cores);

    let pres = inv.to_preserves().expect("inventory preserves");
    let decoded = HostAcceleratorInventory::from_preserves(&pres.value).expect("inventory roundtrip");
    assert_eq!(decoded, inv);
}

#[test]
fn probe_bumps_topology_generation_only_when_hardware_or_interconnect_topology_changes() {
    struct FixedClock(u64);
    impl crate::ports::ComputeTimePort for FixedClock {
        fn now_ticks(&self) -> molten_transport_fabric::fabric::BoundaryResult<u64> {
            Ok(self.0)
        }
    }

    let mut snap = HostSysfsSnapshot {
        host_id: String::from("topo-host"),
        architecture: String::from("x86_64-linux"),
        meminfo: meminfo_gb(MeminfoGib {
            total_gib: 64,
            avail_gib: 48,
        }),
        cpuinfo: String::from("processor\t: 0\nmodel name\t: Test CPU\n"),
        drm_cards: vec![DrmCardSnapshot {
            card_name: String::from("card0"),
            render_node: Some(String::from("/dev/dri/renderD128")),
            vendor_hex: Some(String::from("0x1002")),
            device_hex: Some(String::from("0x1586")),
            vram_total_bytes: Some(4 * GIB),
            vram_used_bytes: Some(GIB),
            gtt_total_bytes: Some(32 * GIB),
            gtt_used_bytes: Some(GIB),
            driver_name: Some(String::from("amdgpu")),
            compatible: None,
            kfd_gfx_target: Some(String::from("gfx1151")),
        }],
        net_links: vec![NetLinkSnapshot {
            name: String::from("enp1s0"),
            mtu: Some(1_500),
            operstate: Some(String::from("up")),
        }],
        ..HostSysfsSnapshot::default()
    };

    let mut probe = LiveHostHardwareProbe::with_clock(
        ProbeConfig::new("authority:topo-host"),
        Some(String::from("topo-host")),
        FixedClock(1_000),
    );

    let first = probe.probe_snapshot(&snap).expect("tick 1");
    assert_eq!(first.offer.revision, 1);
    assert_eq!(first.offer.topology_generation, 1);

    snap.drm_cards[0].vram_used_bytes = Some(2 * GIB);
    let second = probe.probe_snapshot(&snap).expect("tick 2");
    assert_eq!(second.offer.revision, 2);
    assert_eq!(second.offer.topology_generation, 1);

    snap.tenstorrent_chips.push(TenstorrentChipSnapshot {
        index: 0,
        device_path: String::from("/dev/tenstorrent/0"),
        vendor_hex: Some(String::from("0x1e52")),
        device_hex: Some(String::from("0xb140")),
        card_type: Some(String::from("p150a")),
    });
    let third = probe.probe_snapshot(&snap).expect("tick 3");
    assert_eq!(third.offer.revision, 3);
    assert_eq!(third.offer.topology_generation, 2);
    assert_eq!(probe.topology_generation(), 2);
}
