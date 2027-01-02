//! Probed host capacity construction for [`super::LiveHostActuator`].

impl super::LiveHostActuator {
    /// Construct an actuator pre-populated from a real [`ProbedHostResources`] snapshot.
    #[must_use]
    pub fn from_probed(
        probed: &crate::live_probe::ProbedHostResources,
        cgroup_root: Option<std::path::PathBuf>,
        initial_epoch: u64,
    ) -> Self {
        Self::new(super::types::ActuatorConfig {
            cgroup_root,
            current_epoch: initial_epoch,
            pool_quotas: build_pool_quotas(probed),
            default_cpu_affinity_mask: select_default_cpu_affinity(probed),
            cpu_quota_cores: probed.inventory.cpu.logical_cores.clamp(1, super::DEFAULT_CPU_QUOTA_CORES),
            vulkan_icd_by_kind: build_vulkan_icd_map(probed),
        })
    }
}

fn build_pool_quotas(
    probed: &crate::live_probe::ProbedHostResources,
) -> std::collections::BTreeMap<String, super::types::PoolQuota> {
    probed
        .offer
        .pools
        .iter()
        .map(|pool| {
            let matched_dev = probed.inventory.accelerators.iter().find(|dev| {
                pool.id == format!("pool:{}", dev.id)
                    || pool.id == format!("pool:{}-memory", dev.id)
                    || pool.id == format!("pool:{}-chip", dev.id)
                    || pool.id == format!("pool:{}-vram", dev.id)
            });
            let (is_exclusive, device_path, accelerator_kind, device_index) = match matched_dev {
                Some(dev) => (
                    dev.is_exclusive || pool.kind == molten_core::compute_capacity::PoolKind::Chips,
                    Some(dev.device_path.clone()),
                    Some(dev.kind),
                    parse_trailing_index(&dev.id),
                ),
                None => (pool.kind == molten_core::compute_capacity::PoolKind::Chips, None, None, None),
            };
            (pool.id.clone(), super::types::PoolQuota {
                pool_id: pool.id.clone(),
                kind: pool.kind,
                total: pool.allocatable,
                is_exclusive,
                device_path,
                accelerator_kind,
                device_index,
            })
        })
        .collect()
}

fn select_default_cpu_affinity(probed: &crate::live_probe::ProbedHostResources) -> Vec<u32> {
    // Prefer Performance-core bank CPUs when present (for example M2 Ultra P-core banks),
    // falling back to all discovered CPU IDs.
    let p_cores: Vec<u32> = probed
        .inventory
        .cpu
        .banks
        .iter()
        .filter(|bank| bank.kind == crate::live_probe::CpuCoreKind::Performance)
        .flat_map(|bank| bank.cpu_ids.iter().copied())
        .collect();
    if !p_cores.is_empty() {
        return p_cores;
    }
    probed.inventory.cpu.banks.iter().flat_map(|bank| bank.cpu_ids.iter().copied()).collect()
}

fn build_vulkan_icd_map(
    probed: &crate::live_probe::ProbedHostResources,
) -> std::collections::BTreeMap<crate::live_probe::AcceleratorKind, String> {
    let arch = probed.inventory.cpu.architecture.as_str();
    let map: std::collections::BTreeMap<_, _> = probed
        .inventory
        .accelerators
        .iter()
        .filter_map(|dev| match dev.kind {
            crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu if arch.starts_with("x86_64") => Some((
                crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu,
                String::from("/run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json"),
            )),
            crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu if arch.starts_with("aarch64") => Some((
                crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu,
                String::from("/run/opengl-driver/share/vulkan/icd.d/radeon_icd.aarch64.json"),
            )),
            crate::live_probe::AcceleratorKind::AppleG14dGpu if arch.starts_with("aarch64") => Some((
                crate::live_probe::AcceleratorKind::AppleG14dGpu,
                String::from("/run/opengl-driver/share/vulkan/icd.d/asahi_icd.aarch64.json"),
            )),
            crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu
            | crate::live_probe::AcceleratorKind::AppleG14dGpu
            | crate::live_probe::AcceleratorKind::TenstorrentBlackhole
            | crate::live_probe::AcceleratorKind::AmdXdna2Npu
            | crate::live_probe::AcceleratorKind::NvidiaEgpu => None,
        })
        .collect();
    debug_assert!(map.len() <= probed.inventory.accelerators.len());
    debug_assert!(map.values().all(|path| path.ends_with(".json")));
    map
}

fn parse_trailing_index(id: &str) -> Option<u32> {
    id.rsplit('-').next().and_then(|s| s.parse::<u32>().ok())
}
