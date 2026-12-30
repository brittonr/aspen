//! Configuration, quota, and isolation plan types for [`super::LiveComputeActuator`].

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::PathBuf;

use molten_core::compute_capacity::ActivationEvidence;
use molten_core::compute_capacity::Allocation;
use molten_core::compute_capacity::PoolKind;

use super::DEFAULT_CPU_QUOTA_CORES;
use crate::live_probe::AcceleratorKind;

/// Authoritative pool capacity and device mapping tracked by [`super::LiveComputeActuator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolQuota {
    pub pool_id: String,
    pub kind: PoolKind,
    pub total: u64,
    pub is_exclusive: bool,
    pub device_path: Option<String>,
    pub accelerator_kind: Option<AcceleratorKind>,
    pub device_index: Option<u32>,
}

/// Configuration for [`super::LiveComputeActuator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActuatorConfig {
    pub cgroup_root: Option<PathBuf>,
    pub current_epoch: u64,
    pub pool_quotas: BTreeMap<String, PoolQuota>,
    pub default_cpu_affinity_mask: Vec<u32>,
    pub cpu_quota_cores: u32,
    pub vulkan_icd_by_kind: BTreeMap<AcceleratorKind, String>,
}

impl Default for ActuatorConfig {
    fn default() -> Self {
        Self {
            cgroup_root: None,
            current_epoch: 0,
            pool_quotas: BTreeMap::new(),
            default_cpu_affinity_mask: Vec::new(),
            cpu_quota_cores: DEFAULT_CPU_QUOTA_CORES,
            vulkan_icd_by_kind: BTreeMap::new(),
        }
    }
}

/// Deterministic, fail-closed OS isolation plan computed for one active reservation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReservationIsolationPlan {
    pub allocation_id: String,
    pub host_id: String,
    pub view_id: String,
    pub valid_until: u64,
    pub cgroup_name: String,
    pub cgroup_cpu_max: Option<String>,
    pub cgroup_memory_max_bytes: Option<u64>,
    pub cpu_affinity_mask: Vec<u32>,
    pub env_vars: BTreeMap<String, String>,
    pub exclusive_device_locks: BTreeSet<String>,
    pub materialized_cgroup_path: Option<PathBuf>,
}

impl ReservationIsolationPlan {
    /// Render deterministic canonical JSON for CLI and audit inspection.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = crate::live_probe::JsonBuffer::with_capacity(512);
        out.push('{');
        out.push_kv_str("allocation_id", &self.allocation_id, true);
        out.push_kv_str("host_id", &self.host_id, false);
        out.push_kv_str("view_id", &self.view_id, false);
        out.push_kv_u64("valid_until", self.valid_until, false);
        out.push_kv_str("cgroup_name", &self.cgroup_name, false);
        out.push_kv_opt_str("cgroup_cpu_max", self.cgroup_cpu_max.as_deref(), false);
        out.push_kv_opt_u64("cgroup_memory_max_bytes", self.cgroup_memory_max_bytes, false);

        out.push_str(",\"cpu_affinity_mask\":[");
        for (idx, &cpu) in self.cpu_affinity_mask.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&cpu.to_string());
        }
        out.push(']');

        out.push_str(",\"env_vars\":{");
        for (idx, (key, val)) in self.env_vars.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_escaped(key);
            out.push_str("\":\"");
            out.push_escaped(val);
            out.push('"');
        }
        out.push('}');

        out.push_str(",\"exclusive_device_locks\":[");
        for (idx, lock) in self.exclusive_device_locks.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_escaped(lock);
            out.push('"');
        }
        out.push(']');

        let mat_str = self.materialized_cgroup_path.as_ref().map(|p| p.display().to_string());
        out.push_kv_opt_str("materialized_cgroup_path", mat_str.as_deref(), false);
        out.push('}');
        out.into_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ActiveRecord {
    pub(super) allocation: Allocation,
    pub(super) evidence: ActivationEvidence,
    pub(super) plan: ReservationIsolationPlan,
}
