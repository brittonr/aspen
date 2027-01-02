fn build_host_ram_pool_and_view(
    inv: &super::super::HostAcceleratorInventory,
    authority_id: &str,
) -> (molten_core::compute_capacity::Pool, molten_core::compute_capacity::View) {
    let has_unified = inv.accelerators.iter().any(|a| {
        matches!(
            a.kind,
            super::super::AcceleratorKind::AmdRocmVulkanGpu | super::super::AcceleratorKind::AppleG14dGpu
        )
    });
    let ram_kind = if has_unified {
        molten_core::compute_capacity::PoolKind::UnifiedMemoryBytes
    } else {
        molten_core::compute_capacity::PoolKind::DedicatedMemoryBytes
    };
    let ram_total = inv.memory.total_bytes.max(1);
    let ram_free = inv.memory.available_bytes.min(ram_total);
    let ram_used = ram_total.saturating_sub(ram_free);
    let pool = molten_core::compute_capacity::Pool {
        id: String::from("pool:host-ram"),
        kind: ram_kind,
        authority_id: authority_id.to_owned(),
        total: ram_total,
        allocatable: ram_total,
        observed_used: Some(ram_used),
        observed_free: Some(ram_free),
        is_observation_debited: false,
    };
    let view = molten_core::compute_capacity::View {
        id: String::from("view:host-cpu-ram"),
        device_id: super::sanitize_token(super::FallbackToken {
            raw: &format!("host:{}", inv.host_id),
            fallback: "host:unknown",
        }),
        partition_id: None,
        granularity: molten_core::compute_capacity::Granularity::Partition,
        backing_pools: vec![String::from("pool:host-ram")],
        is_grouping_enforced: true,
    };
    debug_assert!(ram_free <= ram_total);
    debug_assert_eq!(ram_used.saturating_add(ram_free), ram_total);
    (pool, view)
}

fn build_chip_pool_and_view(
    dev: &super::super::AcceleratorDevice,
    authority_id: &str,
) -> (molten_core::compute_capacity::Pool, molten_core::compute_capacity::View, String) {
    let pool_id = format!("pool:{}", dev.id);
    let pool = molten_core::compute_capacity::Pool {
        id: pool_id.clone(),
        kind: molten_core::compute_capacity::PoolKind::Chips,
        authority_id: authority_id.to_owned(),
        total: 1,
        allocatable: 1,
        observed_used: Some(0),
        observed_free: Some(1),
        is_observation_debited: false,
    };
    let view = molten_core::compute_capacity::View {
        id: format!("view:{}", dev.id),
        device_id: dev.id.clone(),
        partition_id: None,
        granularity: molten_core::compute_capacity::Granularity::Chip,
        backing_pools: vec![pool_id.clone()],
        is_grouping_enforced: true,
    };
    debug_assert!(!pool_id.is_empty());
    debug_assert_eq!(pool.total, 1);
    (pool, view, pool_id)
}

fn build_nvidia_pools_and_view(
    dev: &super::super::AcceleratorDevice,
    authority_id: &str,
) -> (Vec<molten_core::compute_capacity::Pool>, molten_core::compute_capacity::View) {
    let mut pools = Vec::with_capacity(2);
    let chip_pool = format!("pool:{}-chip", dev.id);
    pools.push(molten_core::compute_capacity::Pool {
        id: chip_pool.clone(),
        kind: molten_core::compute_capacity::PoolKind::Chips,
        authority_id: authority_id.to_owned(),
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
        pools.push(molten_core::compute_capacity::Pool {
            id: vram_pool.clone(),
            kind: molten_core::compute_capacity::PoolKind::DedicatedMemoryBytes,
            authority_id: authority_id.to_owned(),
            total: dev.vram_total_bytes,
            allocatable: dev.vram_total_bytes,
            observed_used: Some(used),
            observed_free: Some(free),
            is_observation_debited: false,
        });
        backing.push(vram_pool);
    }
    let view = molten_core::compute_capacity::View {
        id: format!("view:{}", dev.id),
        device_id: dev.id.clone(),
        partition_id: None,
        granularity: molten_core::compute_capacity::Granularity::Chip,
        backing_pools: backing,
        is_grouping_enforced: true,
    };
    debug_assert!(!pools.is_empty());
    debug_assert_eq!(pools.len(), view.backing_pools.len());
    (pools, view)
}

fn build_unified_gpu_pool_and_view(
    dev: &super::super::AcceleratorDevice,
    authority_id: &str,
) -> (molten_core::compute_capacity::Pool, molten_core::compute_capacity::View) {
    let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes).max(1);
    let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
    let free = total.saturating_sub(used);
    let pool_id = format!("pool:{}-memory", dev.id);
    let pool = molten_core::compute_capacity::Pool {
        id: pool_id.clone(),
        kind: molten_core::compute_capacity::PoolKind::UnifiedMemoryBytes,
        authority_id: authority_id.to_owned(),
        total,
        allocatable: total,
        observed_used: Some(used),
        observed_free: Some(free),
        is_observation_debited: false,
    };
    let view = molten_core::compute_capacity::View {
        id: format!("view:{}", dev.id),
        device_id: dev.id.clone(),
        partition_id: None,
        granularity: molten_core::compute_capacity::Granularity::Partition,
        backing_pools: vec![pool_id],
        is_grouping_enforced: true,
    };
    debug_assert!(used <= total);
    debug_assert_eq!(used.saturating_add(free), total);
    (pool, view)
}

fn build_accelerator_pools_and_views(
    accelerators: &[super::super::AcceleratorDevice],
    authority_id: &str,
) -> (Vec<molten_core::compute_capacity::Pool>, Vec<molten_core::compute_capacity::View>) {
    let mut pools = Vec::with_capacity(accelerators.len().saturating_mul(2));
    let mut views = Vec::with_capacity(accelerators.len().saturating_add(1));
    let mut tt_pool_ids = Vec::with_capacity(accelerators.len());
    for dev in accelerators {
        match dev.kind {
            super::super::AcceleratorKind::TenstorrentBlackhole => {
                let (pool, view, pool_id) = build_chip_pool_and_view(dev, authority_id);
                pools.push(pool);
                views.push(view);
                tt_pool_ids.push(pool_id);
            }
            super::super::AcceleratorKind::AmdXdna2Npu => {
                let (pool, view, _) = build_chip_pool_and_view(dev, authority_id);
                pools.push(pool);
                views.push(view);
            }
            super::super::AcceleratorKind::AmdRocmVulkanGpu | super::super::AcceleratorKind::AppleG14dGpu => {
                let (pool, view) = build_unified_gpu_pool_and_view(dev, authority_id);
                pools.push(pool);
                views.push(view);
            }
            super::super::AcceleratorKind::NvidiaEgpu => {
                let (nv_pools, nv_view) = build_nvidia_pools_and_view(dev, authority_id);
                pools.extend(nv_pools);
                views.push(nv_view);
            }
        }
    }

    if tt_pool_ids.len() >= 2 {
        views.push(molten_core::compute_capacity::View {
            id: String::from("view:tenstorrent-mesh"),
            device_id: String::from("tenstorrent-mesh"),
            partition_id: None,
            granularity: molten_core::compute_capacity::Granularity::Mesh,
            backing_pools: tt_pool_ids,
            is_grouping_enforced: true,
        });
    }
    debug_assert!(pools.len() >= accelerators.len());
    debug_assert!(views.len() >= accelerators.len());
    (pools, views)
}

pub(super) fn build_canonical_entry(
    inv: &super::super::HostAcceleratorInventory,
    inventory_ref: &str,
    config: &super::super::ProbeConfig,
    stamp: super::ObservationStamp,
) -> molten_transport_fabric::fabric::BoundaryResult<molten_core::compute_capacity::Offer> {
    let authority_id = super::sanitize_token(super::FallbackToken {
        raw: &config.authority_id,
        fallback: "authority:local",
    });
    let (ram_pool, ram_view) = build_host_ram_pool_and_view(inv, &authority_id);
    let (accel_pools, accel_views) = build_accelerator_pools_and_views(&inv.accelerators, &authority_id);
    let mut pools = Vec::with_capacity(1usize.saturating_add(accel_pools.len()));
    pools.push(ram_pool);
    pools.extend(accel_pools);
    let mut views = Vec::with_capacity(1usize.saturating_add(accel_views.len()));
    views.push(ram_view);
    views.extend(accel_views);

    let (backend, topology) = summarize_compatibility(inv);
    let offer = molten_core::compute_capacity::Offer {
        schema: String::from(molten_core::compute_capacity::OFFER_SCHEMA),
        host_id: inv.host_id.clone(),
        host_incarnation: super::sanitize_token(super::FallbackToken {
            raw: &config.host_incarnation,
            fallback: "host-inc-1",
        }),
        device_incarnation: super::sanitize_token(super::FallbackToken {
            raw: &config.device_incarnation,
            fallback: "dev-inc-1",
        }),
        provider_profile_ref: inventory_ref.to_string(),
        source_profile_ref: inventory_ref.to_string(),
        revision: stamp.revision,
        topology_generation: config.topology_generation,
        observed_at: stamp.observed_at,
        observation_charge_cursor: None,
        expires_at: stamp.observed_at.saturating_add(config.offer_ttl_ticks),
        health: molten_core::compute_capacity::Health::Healthy,
        label_authority: config.label_authority,
        compatibility: molten_core::compute_capacity::Compatibility {
            backend: Some(backend),
            runtime: Some(String::from("linux-native")),
            architecture: Some(inv.cpu.architecture.clone()),
            topology: Some(topology),
            qualification_refs: vec![inventory_ref.to_string()],
        },
        pools,
        views,
    };

    molten_core::compute_capacity::validate_offer(&offer).map_err(|issue| {
        molten_transport_fabric::fabric::BoundaryError::malformed(format!("probed offer failed validation: {issue:?}"))
    })?;
    debug_assert!(!offer.pools.is_empty());
    debug_assert!(!offer.views.is_empty());
    Ok(offer)
}

fn summarize_compatibility(inv: &super::super::HostAcceleratorInventory) -> (String, String) {
    let tt_count = inv
        .accelerators
        .iter()
        .filter(|a| a.kind == super::super::AcceleratorKind::TenstorrentBlackhole)
        .count();
    let has_amd = inv.accelerators.iter().any(|a| a.kind == super::super::AcceleratorKind::AmdRocmVulkanGpu);
    let has_xdna = inv.accelerators.iter().any(|a| a.kind == super::super::AcceleratorKind::AmdXdna2Npu);
    let has_nvidia = inv.accelerators.iter().any(|a| a.kind == super::super::AcceleratorKind::NvidiaEgpu);
    let has_apple = inv.accelerators.iter().any(|a| a.kind == super::super::AcceleratorKind::AppleG14dGpu);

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

    debug_assert!(!backend.is_empty());
    debug_assert!(!topology.is_empty());
    (backend, topology)
}
