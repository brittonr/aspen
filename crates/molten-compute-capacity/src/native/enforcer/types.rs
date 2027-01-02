//! Configuration, quota, and isolation plan types for [`super::LiveHostActuator`].

/// Authoritative pool capacity and device mapping tracked by [`super::LiveHostActuator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolQuota {
    pub pool_id: String,
    pub kind: molten_core::compute_capacity::PoolKind,
    pub total: u64,
    pub is_exclusive: bool,
    pub device_path: Option<String>,
    pub accelerator_kind: Option<crate::live_probe::AcceleratorKind>,
    pub device_index: Option<u32>,
}

/// Configuration for [`super::LiveHostActuator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActuatorConfig {
    pub cgroup_root: Option<std::path::PathBuf>,
    pub current_epoch: u64,
    pub pool_quotas: std::collections::BTreeMap<String, PoolQuota>,
    pub default_cpu_affinity_mask: Vec<u32>,
    pub cpu_quota_cores: u32,
    pub vulkan_icd_by_kind: std::collections::BTreeMap<crate::live_probe::AcceleratorKind, String>,
}

impl Default for ActuatorConfig {
    fn default() -> Self {
        Self {
            cgroup_root: None,
            current_epoch: 0,
            pool_quotas: std::collections::BTreeMap::new(),
            default_cpu_affinity_mask: Vec::new(),
            cpu_quota_cores: super::DEFAULT_CPU_QUOTA_CORES,
            vulkan_icd_by_kind: std::collections::BTreeMap::new(),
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
    pub env_vars: std::collections::BTreeMap<String, String>,
    pub exclusive_device_locks: std::collections::BTreeSet<String>,
    pub materialized_cgroup_path: Option<std::path::PathBuf>,
}

impl ReservationIsolationPlan {
    /// Render deterministic canonical JSON for CLI and audit inspection.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = crate::native::discovery::codec::JsonBuffer::with_capacity(512);
        let key = crate::native::discovery::codec::JsonKey;
        out.push('{');
        out.push_kv_str(key("allocation_id"), &self.allocation_id, true);
        out.push_kv_str(key("host_id"), &self.host_id, false);
        out.push_kv_str(key("view_id"), &self.view_id, false);
        out.push_kv_u64("valid_until", self.valid_until, false);
        out.push_kv_str(key("cgroup_name"), &self.cgroup_name, false);
        out.push_kv_opt_str("cgroup_cpu_max", self.cgroup_cpu_max.as_deref(), false);
        out.push_kv_opt_u64("cgroup_memory_max_bytes", self.cgroup_memory_max_bytes, false);

        out.push_str(",\"cpu_affinity_mask\":[");
        for (idx, &cpu) in self.cpu_affinity_mask.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_u64(u64::from(cpu));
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
        let rendered = out.into_string();
        debug_assert!(rendered.starts_with('{'));
        debug_assert!(rendered.ends_with('}'));
        rendered
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ActiveRecord {
    pub(super) allocation: molten_core::compute_capacity::Allocation,
    pub(super) evidence: molten_core::compute_capacity::ActivationEvidence,
    pub(super) plan: ReservationIsolationPlan,
}
