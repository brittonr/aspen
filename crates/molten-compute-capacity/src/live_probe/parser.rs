//! Pure deterministic parser converting [`super::snapshot::HostSysfsSnapshot`] into a canonical
//! `molten.compute.offer.v1` and extended [`super::HostAcceleratorInventory`].

mod accelerators;
mod cpu;
mod host;
mod offer;

use molten_transport_fabric::fabric::FabricPortError;
use molten_transport_fabric::fabric::FabricPortResult;

use self::accelerators::parse_accelerators;
use self::cpu::parse_cpu_topology;
use self::host::collect_video_encoders;
use self::host::parse_display_outputs;
use self::host::parse_interconnects;
use self::host::parse_meminfo;
use self::host::update_unified_memory;
use self::offer::build_canonical_offer;
use super::HostAcceleratorInventory;
use super::INVENTORY_SCHEMA;
use super::ProbeConfig;
use super::ProbedHostCapacity;
use super::snapshot::HostSysfsSnapshot;

/// Deterministically parse a [`HostSysfsSnapshot`] into a validated canonical
/// `molten.compute.offer.v1` and [`HostAcceleratorInventory`].
///
/// Pure function: performs zero filesystem, network, or ambient clock operations.
pub fn probe_from_snapshot(
    snapshot: &HostSysfsSnapshot,
    config: &ProbeConfig,
    revision: u64,
    observed_at: u64,
) -> FabricPortResult<ProbedHostCapacity> {
    if revision == 0 || config.offer_ttl_ticks == 0 || config.topology_generation == 0 {
        return Err(FabricPortError::malformed(
            "probe requires positive revision, topology_generation, and offer_ttl_ticks",
        ));
    }
    let host_id = sanitize_token(&snapshot.host_id, "unknown-host");
    let cpu = parse_cpu_topology(snapshot);
    let (mut memory, raw_mem_total) = parse_meminfo(&snapshot.meminfo)?;
    let (accelerators, mut hardware_encoders) = parse_accelerators(snapshot, raw_mem_total);
    update_unified_memory(&mut memory, &accelerators, raw_mem_total);
    hardware_encoders.extend(collect_video_encoders(snapshot));
    let interconnects = parse_interconnects(snapshot);
    let display_outputs = parse_display_outputs(snapshot);

    let inventory = HostAcceleratorInventory {
        schema: String::from(INVENTORY_SCHEMA),
        host_id,
        observed_at,
        cpu,
        memory,
        accelerators,
        interconnects,
        display_outputs,
        hardware_encoders,
    };

    let inventory_record = inventory.to_preserves().map_err(FabricPortError::from)?;
    let inventory_ref = inventory_record.reference;
    let offer = build_canonical_offer(&inventory, &inventory_ref, config, revision, observed_at)?;

    Ok(ProbedHostCapacity {
        offer,
        inventory,
        inventory_ref,
    })
}

fn sanitize_token(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_control() {
            continue;
        }
        if cleaned.len().saturating_add(ch.len_utf8()) > molten_core::compute_capacity::MAX_TEXT {
            break;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() {
        String::from(fallback)
    } else {
        cleaned
    }
}
