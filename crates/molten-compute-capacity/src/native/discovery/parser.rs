//! Pure deterministic parser converting [`super::snapshot::HostSysfsSnapshot`] into a canonical
//! `molten.compute.offer.v1` and extended [`super::HostAcceleratorInventory`].

mod accelerators;
mod host;
mod offer;
#[path = "parser/cpu.rs"]
mod proc;

/// Deterministically parse a [`HostSysfsSnapshot`] into a validated canonical
/// `molten.compute.offer.v1` and [`HostAcceleratorInventory`].
///
/// Pure function: performs zero filesystem, network, or ambient clock operations.
pub fn probe_from_snapshot(
    snapshot: &super::snapshot::HostSysfsSnapshot,
    config: &super::ProbeConfig,
    revision: u64,
    observed_at: u64,
) -> molten_transport_fabric::fabric::FabricPortResult<super::ProbedHostCapacity> {
    if revision == 0 || config.offer_ttl_ticks == 0 || config.topology_generation == 0 {
        return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
            "probe requires positive revision, topology_generation, and offer_ttl_ticks",
        ));
    }
    let host_id = sanitize_token(&snapshot.host_id, "unknown-host");
    let cpu = self::proc::parse_cpu_topology(snapshot);
    let (mut memory, raw_mem_total) = self::host::parse_meminfo(&snapshot.meminfo)?;
    let (accelerators, mut hardware_encoders) = self::accelerators::parse_devices(snapshot, raw_mem_total);
    self::host::update_unified_memory(&mut memory, &accelerators, raw_mem_total);
    hardware_encoders.extend(self::host::collect_video_encoders(snapshot));
    let interconnects = self::host::parse_interconnects(snapshot);
    let display_outputs = self::host::parse_display_outputs(snapshot);

    let inventory = super::HostAcceleratorInventory {
        schema: String::from(super::INVENTORY_SCHEMA),
        host_id,
        observed_at,
        cpu,
        memory,
        accelerators,
        interconnects,
        display_outputs,
        hardware_encoders,
        free_storage_mib: snapshot.free_storage_mib.unwrap_or(0),
        cgroup_v2_delegated: snapshot.cgroup_v2_delegated,
    };

    let inventory_record = inventory.to_preserves().map_err(molten_transport_fabric::fabric::FabricPortError::from)?;
    let inventory_ref = inventory_record.reference;
    let offer = self::offer::build_canonical_offer(&inventory, &inventory_ref, config, revision, observed_at)?;

    Ok(super::ProbedHostCapacity {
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
