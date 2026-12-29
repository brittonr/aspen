//! Probed host capacity construction for [`super::LiveComputeActuator`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use molten_core::compute_capacity::PoolKind;

use super::DEFAULT_CPU_QUOTA_CORES;
use super::LiveComputeActuator;
use super::types::ActuatorConfig;
use super::types::PoolQuota;
use crate::live_probe::AcceleratorKind;
use crate::live_probe::CpuCoreKind;
use crate::live_probe::ProbedHostCapacity;

impl LiveComputeActuator {
    /// Construct an actuator pre-populated from a real [`ProbedHostCapacity`] snapshot.
    #[must_use]
    pub fn from_probed(probed: &ProbedHostCapacity, cgroup_root: Option<PathBuf>, initial_epoch: u64) -> Self {
        let pool_quotas = probed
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
                        dev.is_exclusive || pool.kind == PoolKind::Chips,
                        Some(dev.device_path.clone()),
                        Some(dev.kind),
                        parse_trailing_index(&dev.id),
                    ),
                    None => (pool.kind == PoolKind::Chips, None, None, None),
                };
                (pool.id.clone(), PoolQuota {
                    pool_id: pool.id.clone(),
                    kind: pool.kind,
                    total: pool.allocatable,
                    is_exclusive,
                    device_path,
                    accelerator_kind,
                    device_index,
                })
            })
            .collect::<BTreeMap<_, _>>();

        // Prefer Performance-core bank CPUs when present (for example M2 Ultra P-core banks),
        // falling back to all discovered CPU IDs.
        let mut p_cores: Vec<u32> = probed
            .inventory
            .cpu
            .banks
            .iter()
            .filter(|bank| bank.kind == CpuCoreKind::Performance)
            .flat_map(|bank| bank.cpu_ids.iter().copied())
            .collect();
        if p_cores.is_empty() {
            p_cores = probed.inventory.cpu.banks.iter().flat_map(|bank| bank.cpu_ids.iter().copied()).collect();
        }

        let arch = probed.inventory.cpu.architecture.as_str();
        let vulkan_icd_by_kind = probed
            .inventory
            .accelerators
            .iter()
            .filter_map(|dev| match dev.kind {
                AcceleratorKind::AmdRocmVulkanGpu if arch.starts_with("x86_64") => Some((
                    AcceleratorKind::AmdRocmVulkanGpu,
                    String::from("/run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json"),
                )),
                AcceleratorKind::AmdRocmVulkanGpu if arch.starts_with("aarch64") => Some((
                    AcceleratorKind::AmdRocmVulkanGpu,
                    String::from("/run/opengl-driver/share/vulkan/icd.d/radeon_icd.aarch64.json"),
                )),
                AcceleratorKind::AppleG14dGpu if arch.starts_with("aarch64") => Some((
                    AcceleratorKind::AppleG14dGpu,
                    String::from("/run/opengl-driver/share/vulkan/icd.d/asahi_icd.aarch64.json"),
                )),
                AcceleratorKind::AmdRocmVulkanGpu
                | AcceleratorKind::AppleG14dGpu
                | AcceleratorKind::TenstorrentBlackhole
                | AcceleratorKind::AmdXdna2Npu
                | AcceleratorKind::NvidiaEgpu => None,
            })
            .collect::<BTreeMap<_, _>>();

        Self::new(ActuatorConfig {
            cgroup_root,
            current_epoch: initial_epoch,
            pool_quotas,
            default_cpu_affinity_mask: p_cores,
            cpu_quota_cores: probed.inventory.cpu.logical_cores.clamp(1, DEFAULT_CPU_QUOTA_CORES),
            vulkan_icd_by_kind,
        })
    }
}

fn parse_trailing_index(id: &str) -> Option<u32> {
    id.rsplit('-').next().and_then(|s| s.parse::<u32>().ok())
}
