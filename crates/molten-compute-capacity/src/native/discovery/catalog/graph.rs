//! Deterministic canonical BLAKE3 topology digest over host accelerators and interconnects.

const TOPOLOGY_FINGERPRINT_RECORD: &str = "compute-topology-fingerprint-v1";
const TOPOLOGY_ACCEL_RECORD: &str = "compute-topology-accel-v1";
const TOPOLOGY_LINK_RECORD: &str = "compute-topology-link-v1";

/// Compute a deterministic canonical BLAKE3 digest over the structural accelerator and interconnect
/// topology of `inventory`.
///
/// Intentionally excludes volatile telemetry (`observed_at`, `vram_used_bytes`, `gtt_used_bytes`,
/// free host RAM) so `topology_generation` bumps only when hardware devices or interconnect fabric
/// state actually change.
///
/// # Errors
/// Returns [`molten_node_host::error::Failure`] if canonical Preserves hashing fails.
pub fn derive_topology_digest(
    inventory: &crate::live_probe::HostAcceleratorInventory,
) -> molten_node_host::error::Result<String> {
    let accel_records: Vec<preserves::IOValue> = inventory
        .accelerators
        .iter()
        .map(|dev| {
            molten_preserves_shell::record(TOPOLOGY_ACCEL_RECORD, vec![
                molten_preserves_shell::string(&dev.id),
                molten_preserves_shell::string(dev.kind.as_str()),
                molten_preserves_shell::string(&dev.device_path),
                molten_preserves_shell::u64_value(dev.vram_total_bytes),
                molten_preserves_shell::u64_value(dev.gtt_total_bytes),
                molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(dev.is_hotplug)),
                molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(dev.has_kfd)),
            ])
        })
        .collect();

    let link_records: Vec<preserves::IOValue> = inventory
        .interconnects
        .iter()
        .filter(|link| link.kind != crate::live_probe::InterconnectKind::Other)
        .map(|link| {
            molten_preserves_shell::record(TOPOLOGY_LINK_RECORD, vec![
                molten_preserves_shell::string(&link.name),
                molten_preserves_shell::string(link.kind.as_str()),
                molten_preserves_shell::u64_value(u64::from(link.mtu)),
                molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(link.is_up)),
            ])
        })
        .collect();

    let avd_paths: Vec<preserves::IOValue> = inventory
        .hardware_encoders
        .iter()
        .filter(|enc| enc.kind == crate::live_probe::HardwareEncoderKind::Avd)
        .map(|enc| molten_preserves_shell::string(&enc.device_path))
        .collect();

    let value = molten_preserves_shell::record(TOPOLOGY_FINGERPRINT_RECORD, vec![
        molten_preserves_shell::string(&inventory.host_id),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(inventory.cpu.has_amx)),
        molten_preserves_shell::sequence(accel_records),
        molten_preserves_shell::sequence(link_records),
        molten_preserves_shell::sequence(avd_paths),
    ]);
    let digest = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!digest.is_empty());
    debug_assert!(digest.starts_with("blake3:"));
    Ok(digest)
}
