//! Pure projection from [`HostAcceleratorInventory`] to [`FleetComputeOfferV1`].

use std::collections::BTreeSet;

use super::FLEET_COMPUTE_OFFER_V1_SCHEMA;
use super::FleetAcceleratorGresDescriptor;
use super::FleetAcceleratorKind;
use super::FleetComputeOfferV1;
use super::FleetHotplugState;
use super::FleetInterconnectKind;
use super::FleetInterconnectLink;
use super::MAX_FLEET_ACCELERATORS;
use super::MAX_FLEET_MTU_BYTES;
use super::MAX_FLEET_PEER_LINKS;
use super::MAX_FLEET_TOKEN_BYTES;
use super::MAX_FLEET_VRAM_MIB;
use super::MIN_FLEET_MTU_BYTES;
use super::wire::invalid;
use crate::live_probe::AcceleratorDevice;
use crate::live_probe::AcceleratorKind;
use crate::live_probe::HardwareEncoderKind;
use crate::live_probe::HostAcceleratorInventory;
use crate::live_probe::InterconnectKind;

const BYTES_PER_MIB: u64 = 1_024 * 1_024;

/// Purely project a probed [`HostAcceleratorInventory`] into a Kiln-compatible
/// [`FleetComputeOfferV1`].
#[must_use]
pub fn project_fleet_gres_offer(
    inventory: &HostAcceleratorInventory,
    revision: u64,
    topology_generation: u64,
    observed_at_ms: u64,
) -> FleetComputeOfferV1 {
    let host_id = sanitize_public_token(&inventory.host_id, "unknown-host");
    let effective_revision = revision.max(1);
    let effective_generation = topology_generation.max(1);

    let mut accelerators = Vec::new();
    let mut seen_device_ids = BTreeSet::new();

    for (idx, dev) in inventory.accelerators.iter().enumerate() {
        if accelerators.len() >= MAX_FLEET_ACCELERATORS {
            break;
        }
        let fallback_id = format!("accel-{idx}");
        let device_id = sanitize_public_token(&dev.id, &fallback_id);
        if !seen_device_ids.insert(device_id.clone()) {
            continue;
        }
        let (kind, unified_memory_pool, total_bytes, used_bytes) = classify_device(dev);
        let vram_total_mib = (total_bytes / BYTES_PER_MIB).min(MAX_FLEET_VRAM_MIB);
        let vram_used_mib = (used_bytes / BYTES_PER_MIB).min(vram_total_mib);
        let label = sanitize_label(&dev.model);
        accelerators.push(FleetAcceleratorGresDescriptor {
            device_id,
            kind,
            label,
            vram_total_mib,
            vram_used_mib,
            compute_util_permille: 0,
            unified_memory_pool,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    let is_apple_amx = inventory.cpu.has_amx
        && (inventory.cpu.architecture.starts_with("aarch64")
            || inventory.cpu.model_name.to_ascii_lowercase().contains("apple"));
    if is_apple_amx
        && accelerators.len() < MAX_FLEET_ACCELERATORS
        && seen_device_ids.insert(String::from("apple-amx-0"))
    {
        accelerators.push(FleetAcceleratorGresDescriptor {
            device_id: String::from("apple-amx-0"),
            kind: FleetAcceleratorKind::AppleAmx,
            label: Some(String::from("Apple AMX")),
            vram_total_mib: 0,
            vram_used_mib: 0,
            compute_util_permille: 0,
            unified_memory_pool: true,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    for (idx, enc) in inventory.hardware_encoders.iter().filter(|enc| enc.kind == HardwareEncoderKind::Avd).enumerate()
    {
        if accelerators.len() >= MAX_FLEET_ACCELERATORS {
            break;
        }
        let device_id = format!("avd-encoder-{idx}");
        if !seen_device_ids.insert(device_id.clone()) {
            continue;
        }
        accelerators.push(FleetAcceleratorGresDescriptor {
            device_id,
            kind: FleetAcceleratorKind::AvdMediaEncoder,
            label: sanitize_label(&enc.label),
            vram_total_mib: 0,
            vram_used_mib: 0,
            compute_util_permille: 0,
            unified_memory_pool: false,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    let mut peer_links = Vec::new();
    for link in &inventory.interconnects {
        if peer_links.len() >= MAX_FLEET_PEER_LINKS {
            break;
        }
        let Some((transport, default_mtu, bandwidth_gbps)) = classify_peer_link(link.kind, &link.name) else {
            continue;
        };
        let mtu_bytes = if link.mtu < MIN_FLEET_MTU_BYTES {
            default_mtu
        } else {
            link.mtu.min(MAX_FLEET_MTU_BYTES)
        };
        let sanitized_name = sanitize_public_token(&link.name, "link");
        let mut peer_host = sanitize_public_token(&format!("iface:{sanitized_name}"), "iface:link");
        if peer_host == host_id {
            peer_host = sanitize_public_token(&format!("peer:{sanitized_name}"), "peer:link");
        }
        if peer_host == host_id {
            continue;
        }
        peer_links.push(FleetInterconnectLink {
            peer_host,
            transport,
            mtu_bytes,
            bandwidth_gbps,
            healthy: link.is_up,
        });
    }

    FleetComputeOfferV1 {
        schema: String::from(FLEET_COMPUTE_OFFER_V1_SCHEMA),
        host_id,
        revision: effective_revision,
        topology_generation: effective_generation,
        observed_at_ms,
        accelerators,
        warm_model_digests: BTreeSet::new(),
        kv_cache_prefixes: BTreeSet::new(),
        peer_links,
    }
}

/// Purely convert a probed [`HostAcceleratorInventory`] into a validated, bounded Kiln-compatible
/// `molten.compute.offer.v1` JSON document (`<= 65,536` bytes).
///
/// # Errors
/// Returns [`molten_node_host::error::Failure`] if validation or byte bounds fail.
pub fn to_fleet_gres_offer_json(
    inventory: &HostAcceleratorInventory,
    revision: u64,
    topology_generation: u64,
    observed_at_ms: u64,
) -> molten_node_host::error::Result<String> {
    let offer = project_fleet_gres_offer(inventory, revision, topology_generation, observed_at_ms);
    let bytes = offer.to_bounded_json_bytes()?;
    String::from_utf8(bytes).map_err(|err| invalid(format!("fleet compute offer utf8 error: {err}")))
}

fn classify_device(dev: &AcceleratorDevice) -> (FleetAcceleratorKind, bool, u64, u64) {
    match dev.kind {
        AcceleratorKind::AmdRocmVulkanGpu => {
            if dev.gtt_total_bytes > 0 {
                let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
                let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
                (FleetAcceleratorKind::AmdRocmGpu, true, total, used)
            } else {
                let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
                (FleetAcceleratorKind::AmdRocmGpu, false, dev.vram_total_bytes, used)
            }
        }
        AcceleratorKind::TenstorrentBlackhole => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (FleetAcceleratorKind::TenstorrentBlackhole, false, dev.vram_total_bytes, used)
        }
        AcceleratorKind::AmdXdna2Npu => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (FleetAcceleratorKind::AmdXdnaNpu, false, dev.vram_total_bytes, used)
        }
        AcceleratorKind::NvidiaEgpu => {
            let is_gb10 = dev.model.to_ascii_lowercase().contains("gb10");
            let kind = if is_gb10 {
                FleetAcceleratorKind::NvidiaGb10
            } else {
                FleetAcceleratorKind::NvidiaCudaGpu
            };
            let is_unified = is_gb10 || dev.gtt_total_bytes > 0;
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (kind, is_unified, total, used)
        }
        AcceleratorKind::AppleG14dGpu => {
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (FleetAcceleratorKind::AppleG14dGpu, true, total, used)
        }
    }
}

fn classify_peer_link(kind: InterconnectKind, name: &str) -> Option<(FleetInterconnectKind, u32, u32)> {
    match kind {
        InterconnectKind::Thunderbolt => Some((FleetInterconnectKind::Thunderbolt, 65_520, 40)),
        InterconnectKind::Rdma => {
            let lower = name.to_ascii_lowercase();
            let transport = if lower.starts_with("roce") {
                FleetInterconnectKind::RoceV2
            } else if lower.starts_with("ib") {
                FleetInterconnectKind::InfiniBand
            } else {
                FleetInterconnectKind::Rdma
            };
            Some((transport, 4_096, 100))
        }
        InterconnectKind::Ethernet => Some((FleetInterconnectKind::Ethernet, 1_500, 10)),
        InterconnectKind::Other => None,
    }
}

fn sanitize_public_token(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    let mut is_prev_dot = false;
    for ch in raw.trim().chars() {
        if cleaned.len() >= MAX_FLEET_TOKEN_BYTES {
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
        if cleaned.len().saturating_add(ch.len_utf8()) > MAX_FLEET_TOKEN_BYTES {
            break;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() { None } else { Some(cleaned) }
}
