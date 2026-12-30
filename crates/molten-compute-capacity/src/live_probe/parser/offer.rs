use molten_core::compute_capacity::Compatibility;
use molten_core::compute_capacity::Granularity;
use molten_core::compute_capacity::Health;
use molten_core::compute_capacity::OFFER_SCHEMA;
use molten_core::compute_capacity::Offer;
use molten_core::compute_capacity::Pool;
use molten_core::compute_capacity::PoolKind;
use molten_core::compute_capacity::View;
use molten_transport_fabric::fabric::FabricPortError;
use molten_transport_fabric::fabric::FabricPortResult;

use super::super::AcceleratorKind;
use super::super::HostAcceleratorInventory;
use super::super::ProbeConfig;
use super::sanitize_token;

pub(super) fn build_canonical_offer(
    inv: &HostAcceleratorInventory,
    inventory_ref: &str,
    config: &ProbeConfig,
    revision: u64,
    observed_at: u64,
) -> FabricPortResult<Offer> {
    let authority_id = sanitize_token(&config.authority_id, "authority:local");
    let max_pools = 1usize.saturating_add(inv.accelerators.len().saturating_mul(2));
    let max_views = 2usize.saturating_add(inv.accelerators.len());
    let mut pools = Vec::with_capacity(max_pools);
    let mut views = Vec::with_capacity(max_views);

    let has_unified = inv
        .accelerators
        .iter()
        .any(|a| matches!(a.kind, AcceleratorKind::AmdRocmVulkanGpu | AcceleratorKind::AppleG14dGpu));
    let ram_kind = if has_unified {
        PoolKind::UnifiedMemoryBytes
    } else {
        PoolKind::DedicatedMemoryBytes
    };
    let ram_total = inv.memory.total_bytes.max(1);
    let ram_free = inv.memory.available_bytes.min(ram_total);
    let ram_used = ram_total.saturating_sub(ram_free);
    pools.push(Pool {
        id: String::from("pool:host-ram"),
        kind: ram_kind,
        authority_id: authority_id.clone(),
        total: ram_total,
        allocatable: ram_total,
        observed_used: Some(ram_used),
        observed_free: Some(ram_free),
        is_observation_debited: false,
    });
    views.push(View {
        id: String::from("view:host-cpu-ram"),
        device_id: sanitize_token(&format!("host:{}", inv.host_id), "host:unknown"),
        partition_id: None,
        granularity: Granularity::Partition,
        backing_pools: vec![String::from("pool:host-ram")],
        is_grouping_enforced: true,
    });

    let mut tt_pool_ids = Vec::with_capacity(inv.accelerators.len());
    for dev in &inv.accelerators {
        match dev.kind {
            AcceleratorKind::TenstorrentBlackhole => {
                let pool_id = format!("pool:{}", dev.id);
                pools.push(Pool {
                    id: pool_id.clone(),
                    kind: PoolKind::Chips,
                    authority_id: authority_id.clone(),
                    total: 1,
                    allocatable: 1,
                    observed_used: Some(0),
                    observed_free: Some(1),
                    is_observation_debited: false,
                });
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Chip,
                    backing_pools: vec![pool_id.clone()],
                    is_grouping_enforced: true,
                });
                tt_pool_ids.push(pool_id);
            }
            AcceleratorKind::AmdXdna2Npu => {
                let pool_id = format!("pool:{}", dev.id);
                pools.push(Pool {
                    id: pool_id.clone(),
                    kind: PoolKind::Chips,
                    authority_id: authority_id.clone(),
                    total: 1,
                    allocatable: 1,
                    observed_used: Some(0),
                    observed_free: Some(1),
                    is_observation_debited: false,
                });
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Chip,
                    backing_pools: vec![pool_id],
                    is_grouping_enforced: true,
                });
            }
            AcceleratorKind::AmdRocmVulkanGpu | AcceleratorKind::AppleG14dGpu => {
                let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes).max(1);
                let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
                let free = total.saturating_sub(used);
                let pool_id = format!("pool:{}-memory", dev.id);
                pools.push(Pool {
                    id: pool_id.clone(),
                    kind: PoolKind::UnifiedMemoryBytes,
                    authority_id: authority_id.clone(),
                    total,
                    allocatable: total,
                    observed_used: Some(used),
                    observed_free: Some(free),
                    is_observation_debited: false,
                });
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Partition,
                    backing_pools: vec![pool_id],
                    is_grouping_enforced: true,
                });
            }
            AcceleratorKind::NvidiaEgpu => {
                let chip_pool = format!("pool:{}-chip", dev.id);
                pools.push(Pool {
                    id: chip_pool.clone(),
                    kind: PoolKind::Chips,
                    authority_id: authority_id.clone(),
                    total: 1,
                    allocatable: 1,
                    observed_used: Some(0),
                    observed_free: Some(1),
                    is_observation_debited: false,
                });
                let mut backing = vec![chip_pool];
                if dev.vram_total_bytes > 0 {
                    let vram_pool = format!("pool:{}-vram", dev.id);
                    let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
                    let free = dev.vram_total_bytes.saturating_sub(used);
                    pools.push(Pool {
                        id: vram_pool.clone(),
                        kind: PoolKind::DedicatedMemoryBytes,
                        authority_id: authority_id.clone(),
                        total: dev.vram_total_bytes,
                        allocatable: dev.vram_total_bytes,
                        observed_used: Some(used),
                        observed_free: Some(free),
                        is_observation_debited: false,
                    });
                    backing.push(vram_pool);
                }
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Chip,
                    backing_pools: backing,
                    is_grouping_enforced: true,
                });
            }
        }
    }

    if tt_pool_ids.len() >= 2 {
        views.push(View {
            id: String::from("view:tenstorrent-mesh"),
            device_id: String::from("tenstorrent-mesh"),
            partition_id: None,
            granularity: Granularity::Mesh,
            backing_pools: tt_pool_ids,
            is_grouping_enforced: true,
        });
    }

    let (backend, topology) = summarize_compatibility(inv);
    let offer = Offer {
        schema: String::from(OFFER_SCHEMA),
        host_id: inv.host_id.clone(),
        host_incarnation: sanitize_token(&config.host_incarnation, "host-inc-1"),
        device_incarnation: sanitize_token(&config.device_incarnation, "dev-inc-1"),
        provider_profile_ref: inventory_ref.to_string(),
        source_profile_ref: inventory_ref.to_string(),
        revision,
        topology_generation: config.topology_generation,
        observed_at,
        observation_charge_cursor: None,
        expires_at: observed_at.saturating_add(config.offer_ttl_ticks),
        health: Health::Healthy,
        label_authority: config.label_authority,
        compatibility: Compatibility {
            backend: Some(backend),
            runtime: Some(String::from("linux-native")),
            architecture: Some(inv.cpu.architecture.clone()),
            topology: Some(topology),
            qualification_refs: vec![inventory_ref.to_string()],
        },
        pools,
        views,
    };

    molten_core::compute_capacity::validate_offer(&offer)
        .map_err(|issue| FabricPortError::malformed(format!("probed offer failed validation: {issue:?}")))?;
    Ok(offer)
}

fn summarize_compatibility(inv: &HostAcceleratorInventory) -> (String, String) {
    let tt_count = inv.accelerators.iter().filter(|a| a.kind == AcceleratorKind::TenstorrentBlackhole).count();
    let has_amd = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::AmdRocmVulkanGpu);
    let has_xdna = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::AmdXdna2Npu);
    let has_nvidia = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::NvidiaEgpu);
    let has_apple = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::AppleG14dGpu);

    let backend = match (tt_count > 0, has_nvidia, has_amd, has_apple) {
        (true, _, _, _) => String::from("tenstorrent"),
        (false, true, true, _) => String::from("rocm-cuda-hybrid"),
        (false, true, false, _) => String::from("cuda"),
        (false, false, true, _) => String::from("rocm-vulkan"),
        (false, false, false, true) => String::from("apple-g14d"),
        (false, false, false, false) => String::from("cpu-only"),
    };

    let topology = match (tt_count > 0, has_amd, has_nvidia, has_xdna, has_apple) {
        (true, _, _, _, _) => format!("p150a-x{tt_count}"),
        (false, true, true, true, _) => String::from("strix-halo-xdna2-egpu"),
        (false, true, true, false, _) => String::from("strix-halo-egpu"),
        (false, true, false, _, _) => String::from("strix-halo-unified"),
        (false, false, _, _, true) => String::from("m2-ultra-pe-banks"),
        (false, false, _, _, false) => String::from("homogeneous-cpu"),
    };

    (backend, topology)
}
