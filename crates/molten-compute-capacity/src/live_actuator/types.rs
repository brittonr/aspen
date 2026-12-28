//! Configuration, quota, and isolation plan types for [`super::LiveComputeActuator`].

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::Write as _;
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
        let mut out = String::with_capacity(512);
        out.push('{');
        push_str(&mut out, "allocation_id", &self.allocation_id, true);
        push_str(&mut out, "host_id", &self.host_id, false);
        push_str(&mut out, "view_id", &self.view_id, false);
        push_u64(&mut out, "valid_until", self.valid_until, false);
        push_str(&mut out, "cgroup_name", &self.cgroup_name, false);
        push_opt_str(&mut out, "cgroup_cpu_max", self.cgroup_cpu_max.as_deref(), false);
        push_opt_u64(&mut out, "cgroup_memory_max_bytes", self.cgroup_memory_max_bytes, false);

        out.push_str(",\"cpu_affinity_mask\":[");
        for (idx, &cpu) in self.cpu_affinity_mask.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let _ = write!(&mut out, "{cpu}");
        }
        out.push(']');

        out.push_str(",\"env_vars\":{");
        for (idx, (key, val)) in self.env_vars.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            crate::live_probe::codec_escape(&mut out, key);
            out.push_str("\":\"");
            crate::live_probe::codec_escape(&mut out, val);
            out.push('"');
        }
        out.push('}');

        out.push_str(",\"exclusive_device_locks\":[");
        for (idx, lock) in self.exclusive_device_locks.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            crate::live_probe::codec_escape(&mut out, lock);
            out.push('"');
        }
        out.push(']');

        let mat_str = self.materialized_cgroup_path.as_ref().map(|p| p.display().to_string());
        push_opt_str(&mut out, "materialized_cgroup_path", mat_str.as_deref(), false);
        out.push('}');
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ActiveRecord {
    pub(super) allocation: Allocation,
    pub(super) evidence: ActivationEvidence,
    pub(super) plan: ReservationIsolationPlan,
}

fn push_str(out: &mut String, key: &str, value: &str, is_first: bool) {
    if !is_first {
        out.push(',');
    }
    out.push('"');
    crate::live_probe::codec_escape(out, key);
    out.push_str("\":\"");
    crate::live_probe::codec_escape(out, value);
    out.push('"');
}

fn push_opt_str(out: &mut String, key: &str, value: Option<&str>, is_first: bool) {
    if !is_first {
        out.push(',');
    }
    out.push('"');
    crate::live_probe::codec_escape(out, key);
    out.push_str("\":");
    match value {
        Some(v) => {
            out.push('"');
            crate::live_probe::codec_escape(out, v);
            out.push('"');
        }
        None => out.push_str("null"),
    }
}

fn push_u64(out: &mut String, key: &str, value: u64, is_first: bool) {
    if !is_first {
        out.push(',');
    }
    out.push('"');
    crate::live_probe::codec_escape(out, key);
    out.push_str("\":");
    let _ = write!(out, "{value}");
}

fn push_opt_u64(out: &mut String, key: &str, value: Option<u64>, is_first: bool) {
    if !is_first {
        out.push(',');
    }
    out.push('"');
    crate::live_probe::codec_escape(out, key);
    out.push_str("\":");
    match value {
        Some(v) => {
            let _ = write!(out, "{v}");
        }
        None => out.push_str("null"),
    }
}
