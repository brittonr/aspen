//! Pure projection from [`HostAcceleratorInventory`] to [`FleetComputeOfferV1`].

const BYTES_PER_MIB: u64 = 1_024 * 1_024;

fn project_accelerators(
    inventory: &crate::live_probe::HostAcceleratorInventory,
    effective_generation: u64,
) -> Vec<super::FleetAcceleratorGresDescriptor> {
    let mut accelerators = Vec::new();
    let mut seen_device_ids = std::collections::BTreeSet::new();

    for (idx, dev) in inventory.accelerators.iter().enumerate() {
        if accelerators.len() >= super::MAX_FLEET_ACCELERATORS {
            break;
        }
        let fallback_id = format!("accel-{idx}");
        let device_id = sanitize_public_token(&dev.id, &fallback_id);
        if !seen_device_ids.insert(device_id.clone()) {
            continue;
        }
        let (kind, unified_memory_pool, total_bytes, used_bytes) = classify_device(dev);
        let vram_total_mib = (total_bytes / BYTES_PER_MIB).min(super::MAX_FLEET_VRAM_MIB);
        let vram_used_mib = (used_bytes / BYTES_PER_MIB).min(vram_total_mib);
        let label = sanitize_label(&dev.model);
        accelerators.push(super::FleetAcceleratorGresDescriptor {
            device_id,
            kind,
            label,
            vram_total_mib,
            vram_used_mib,
            compute_util_permille: 0,
            unified_memory_pool,
            hotplug_state: super::FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    let extra = build_apple_and_avd_accelerators(inventory, effective_generation, accelerators.len(), &seen_device_ids);
    accelerators.extend(extra);
    accelerators
}

fn build_apple_and_avd_accelerators(
    inventory: &crate::live_probe::HostAcceleratorInventory,
    effective_generation: u64,
    existing_count: usize,
    seen_device_ids: &std::collections::BTreeSet<String>,
) -> Vec<super::FleetAcceleratorGresDescriptor> {
    let mut added = Vec::with_capacity(super::MAX_FLEET_ACCELERATORS);
    let mut local_seen = seen_device_ids.clone();
    let is_apple_amx = inventory.cpu.has_amx
        && (inventory.cpu.architecture.starts_with("aarch64")
            || inventory.cpu.model_name.to_ascii_lowercase().contains("apple"));
    if is_apple_amx
        && existing_count.saturating_add(added.len()) < super::MAX_FLEET_ACCELERATORS
        && local_seen.insert(String::from("apple-amx-0"))
    {
        added.push(super::FleetAcceleratorGresDescriptor {
            device_id: String::from("apple-amx-0"),
            kind: super::FleetAcceleratorKind::AppleAmx,
            label: Some(String::from("Apple AMX")),
            vram_total_mib: 0,
            vram_used_mib: 0,
            compute_util_permille: 0,
            unified_memory_pool: true,
            hotplug_state: super::FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    for (idx, enc) in inventory
        .hardware_encoders
        .iter()
        .filter(|enc| enc.kind == crate::live_probe::HardwareEncoderKind::Avd)
        .enumerate()
    {
        if existing_count.saturating_add(added.len()) >= super::MAX_FLEET_ACCELERATORS {
            break;
        }
        let device_id = format!("avd-encoder-{idx}");
        if !local_seen.insert(device_id.clone()) {
            continue;
        }
        added.push(super::FleetAcceleratorGresDescriptor {
            device_id,
            kind: super::FleetAcceleratorKind::AvdMediaEncoder,
            label: sanitize_label(&enc.label),
            vram_total_mib: 0,
            vram_used_mib: 0,
            compute_util_permille: 0,
            unified_memory_pool: false,
            hotplug_state: super::FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }
    added
}

fn project_peer_links(
    interconnects: &[crate::live_probe::InterconnectLink],
    host_id: &str,
) -> Vec<super::FleetInterconnectLink> {
    let mut peer_links = Vec::new();
    for link in interconnects {
        if peer_links.len() >= super::MAX_FLEET_PEER_LINKS {
            break;
        }
        let Some((transport, default_mtu, bandwidth_gbps)) = classify_peer_link(link.kind, &link.name) else {
            continue;
        };
        let mtu_bytes = if link.mtu < super::MIN_FLEET_MTU_BYTES {
            default_mtu
        } else {
            link.mtu.min(super::MAX_FLEET_MTU_BYTES)
        };
        let sanitized_name = sanitize_public_token(&link.name, "link");
        let mut peer_host = sanitize_public_token(&format!("iface:{sanitized_name}"), "iface:link");
        if peer_host == host_id {
            peer_host = sanitize_public_token(&format!("peer:{sanitized_name}"), "peer:link");
        }
        if peer_host == host_id {
            continue;
        }
        peer_links.push(super::FleetInterconnectLink {
            peer_host,
            transport,
            mtu_bytes,
            bandwidth_gbps,
            healthy: link.is_up,
        });
    }
    peer_links
}

fn project_views(views: &[molten_core::compute_capacity::View]) -> Vec<super::FleetComputeViewSummary> {
    let mut projected = Vec::with_capacity(views.len().min(super::MAX_FLEET_ACCELERATORS));
    let mut seen_view_ids = std::collections::BTreeSet::new();
    for (idx, view) in views.iter().enumerate() {
        if projected.len() >= super::MAX_FLEET_ACCELERATORS {
            break;
        }
        let fallback_id = format!("view-{idx}");
        let id = sanitize_public_token(&view.id, &fallback_id);
        if !seen_view_ids.insert(id.clone()) {
            continue;
        }
        let mut backing_pools = Vec::with_capacity(view.backing_pools.len().min(super::MAX_FLEET_ACCELERATORS));
        let mut seen_pools = std::collections::BTreeSet::new();
        for (pidx, pool_id) in view.backing_pools.iter().enumerate() {
            if backing_pools.len() >= super::MAX_FLEET_ACCELERATORS {
                break;
            }
            let fallback_pool = format!("pool-{pidx}");
            let sanitized_pool = sanitize_public_token(pool_id, &fallback_pool);
            if seen_pools.insert(sanitized_pool.clone()) {
                backing_pools.push(sanitized_pool);
            }
        }
        if backing_pools.is_empty() {
            continue;
        }
        projected.push(super::FleetComputeViewSummary {
            id,
            granularity: String::from(granularity_wire_str(view.granularity)),
            backing_pools,
            is_grouping_enforced: view.is_grouping_enforced,
        });
    }
    projected
}

const fn granularity_wire_str(granularity: molten_core::compute_capacity::Granularity) -> &'static str {
    match granularity {
        molten_core::compute_capacity::Granularity::Chip => "chip",
        molten_core::compute_capacity::Granularity::MmioBundle => "mmio-bundle",
        molten_core::compute_capacity::Granularity::Tray => "tray",
        molten_core::compute_capacity::Granularity::Mesh => "mesh",
        molten_core::compute_capacity::Granularity::Partition => "partition",
        molten_core::compute_capacity::Granularity::Alias => "alias",
    }
}

/// Purely project a probed [`HostAcceleratorInventory`], advertised views, and active reservation
/// deductions into a Kiln-compatible [`FleetComputeOfferV1`].
#[must_use]
pub fn project_fleet_gres_offer(
    inventory: &crate::live_probe::HostAcceleratorInventory,
    views: &[molten_core::compute_capacity::View],
    deductions: molten_node_host::compute_agent::HostReservationDeductions,
    revision: u64,
    topology_generation: u64,
    observed_at_ms: u64,
) -> super::FleetComputeOfferV1 {
    let host_id = sanitize_public_token(&inventory.host_id, "unknown-host");
    let effective_revision = revision.max(1);
    let effective_generation = topology_generation.max(1);
    let accelerators = project_accelerators(inventory, effective_generation);
    let peer_links = project_peer_links(&inventory.interconnects, &host_id);
    let projected_views = project_views(views);
    let total_memory_mib = (inventory.memory.total_bytes / BYTES_PER_MIB).min(super::MAX_FLEET_VRAM_MIB);
    let base_free_memory_mib = (inventory.memory.available_bytes / BYTES_PER_MIB).min(total_memory_mib);
    let free_memory_mib = base_free_memory_mib.saturating_sub(deductions.reserved_memory_mib).min(total_memory_mib);
    let free_cpu_cores = inventory.cpu.logical_cores.saturating_sub(deductions.reserved_cpu_cores);
    let free_storage_mib = inventory.free_storage_mib.min(super::MAX_FLEET_VRAM_MIB);

    super::FleetComputeOfferV1 {
        schema: String::from(super::FLEET_COMPUTE_OFFER_V1_SCHEMA),
        host_id,
        revision: effective_revision,
        topology_generation: effective_generation,
        observed_at_ms,
        free_cpu_cores,
        free_memory_mib,
        total_memory_mib,
        free_storage_mib,
        cgroup_v2_delegated: inventory.cgroup_v2_delegated,
        accelerators,
        warm_model_digests: std::collections::BTreeSet::new(),
        kv_cache_prefixes: std::collections::BTreeSet::new(),
        peer_links,
        views: projected_views,
    }
}

/// Purely convert a probed [`HostAcceleratorInventory`], advertised views, and active reservation
/// deductions into a validated, bounded Kiln-compatible `molten.compute.offer.v1` JSON document
/// (`<= 65,536` bytes).
///
/// # Errors
/// Returns [`molten_node_host::error::Failure`] if validation or byte bounds fail.
pub fn to_fleet_gres_offer_json(
    inventory: &crate::live_probe::HostAcceleratorInventory,
    views: &[molten_core::compute_capacity::View],
    deductions: molten_node_host::compute_agent::HostReservationDeductions,
    revision: u64,
    topology_generation: u64,
    observed_at_ms: u64,
) -> molten_node_host::error::Result<String> {
    let offer = project_fleet_gres_offer(inventory, views, deductions, revision, topology_generation, observed_at_ms);
    let bytes = offer.to_bounded_json_bytes()?;
    String::from_utf8(bytes).map_err(|err| super::wire::invalid(format!("fleet compute offer utf8 error: {err}")))
}

fn classify_device(dev: &crate::live_probe::AcceleratorDevice) -> (super::FleetAcceleratorKind, bool, u64, u64) {
    match dev.kind {
        crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu => {
            if dev.gtt_total_bytes > 0 {
                let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
                let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
                (super::FleetAcceleratorKind::AmdRocmGpu, true, total, used)
            } else {
                let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
                (super::FleetAcceleratorKind::AmdRocmGpu, false, dev.vram_total_bytes, used)
            }
        }
        crate::live_probe::AcceleratorKind::TenstorrentBlackhole => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (super::FleetAcceleratorKind::TenstorrentBlackhole, false, dev.vram_total_bytes, used)
        }
        crate::live_probe::AcceleratorKind::AmdXdna2Npu => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (super::FleetAcceleratorKind::AmdXdnaNpu, false, dev.vram_total_bytes, used)
        }
        crate::live_probe::AcceleratorKind::NvidiaEgpu => {
            let is_gb10 = dev.model.to_ascii_lowercase().contains("gb10");
            let kind = if is_gb10 {
                super::FleetAcceleratorKind::NvidiaGb10
            } else {
                super::FleetAcceleratorKind::NvidiaCudaGpu
            };
            let is_unified = is_gb10 || dev.gtt_total_bytes > 0;
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (kind, is_unified, total, used)
        }
        crate::live_probe::AcceleratorKind::AppleG14dGpu => {
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (super::FleetAcceleratorKind::AppleG14dGpu, true, total, used)
        }
    }
}

fn classify_peer_link(
    kind: crate::live_probe::InterconnectKind,
    name: &str,
) -> Option<(super::FleetInterconnectKind, u32, u32)> {
    match kind {
        crate::live_probe::InterconnectKind::Thunderbolt => {
            Some((super::FleetInterconnectKind::Thunderbolt, 65_520, 40))
        }
        crate::live_probe::InterconnectKind::Rdma => {
            let lower = name.to_ascii_lowercase();
            let transport = if lower.starts_with("roce") {
                super::FleetInterconnectKind::RoceV2
            } else if lower.starts_with("ib") {
                super::FleetInterconnectKind::InfiniBand
            } else {
                super::FleetInterconnectKind::Rdma
            };
            Some((transport, 4_096, 100))
        }
        crate::live_probe::InterconnectKind::Ethernet => Some((super::FleetInterconnectKind::Ethernet, 1_500, 10)),
        crate::live_probe::InterconnectKind::Other => None,
    }
}

fn sanitize_public_token(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    let mut is_prev_dot = false;
    for ch in raw.trim().chars() {
        if cleaned.len() >= super::MAX_FLEET_TOKEN_BYTES {
            break;
        }
        let mapped = if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':' | '@' | '+') {
            ch
        } else if ch.is_control() {
            continue;
        } else {
            '-'
        };
        if mapped == '.' && is_prev_dot {
            continue;
        }
        is_prev_dot = mapped == '.';
        cleaned.push(mapped);
    }
    if cleaned.is_empty() {
        String::from(fallback)
    } else {
        cleaned
    }
}

fn sanitize_label(raw: &str) -> Option<String> {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        if ch.is_control() {
            continue;
        }
        if cleaned.len().saturating_add(ch.len_utf8()) > super::MAX_FLEET_TOKEN_BYTES {
            break;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() { None } else { Some(cleaned) }
}
