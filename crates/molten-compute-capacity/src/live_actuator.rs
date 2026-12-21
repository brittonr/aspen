//! Real fail-closed compute reservation actuator implementing [`crate::ports::ComputeBackendPort`].
//!
//! Enforces `molten.compute.reservation.v1` leases with deterministic isolation plans
//! ([`ReservationIsolationPlan`]), exclusive chip/device locking, non-oversubscription accounting,
//! monotonic lease-expiry reaping, and optional symlink-safe cgroup v2 materialization/teardown.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;

use molten_core::compute_capacity::ActivationEvidence;
use molten_core::compute_capacity::Allocation;
use molten_core::compute_capacity::BackendReleaseEvidence;
use molten_core::compute_capacity::EnforcementStrength;
use molten_core::compute_capacity::MAX_ITEMS;
use molten_core::compute_capacity::PoolKind;
use molten_core::compute_capacity::RESERVATION_SCHEMA;
use molten_node_host::compute_agent::host_fs;

use crate::live_probe::AcceleratorKind;
use crate::live_probe::CpuCoreKind;
use crate::live_probe::ProbedHostCapacity;
use crate::ports::BackendIssue;
use crate::ports::ComputeBackendPort;

const CGROUP_PERIOD_US: u64 = 100_000;
const DEFAULT_CPU_QUOTA_CORES: u32 = 4;

/// Authoritative pool capacity and device mapping tracked by [`LiveComputeActuator`].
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

/// Configuration for [`LiveComputeActuator`].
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
struct ActiveRecord {
    allocation: Allocation,
    evidence: ActivationEvidence,
    plan: ReservationIsolationPlan,
}

/// Real compute reservation actuator enforcing exclusive locks, capacity ceilings, lease expiry,
/// and optional cgroup v2 directory materialization/teardown.
#[derive(Debug, Clone)]
pub struct LiveComputeActuator {
    config: ActuatorConfig,
    active: BTreeMap<String, ActiveRecord>,
    retired_releases: BTreeMap<String, BackendReleaseEvidence>,
    retired_order: VecDeque<String>,
    exclusive_locks: BTreeMap<String, String>,
    pool_allocated: BTreeMap<String, u64>,
}

impl LiveComputeActuator {
    /// Construct an actuator from an explicit [`ActuatorConfig`].
    #[must_use]
    pub fn new(config: ActuatorConfig) -> Self {
        Self {
            config,
            active: BTreeMap::new(),
            retired_releases: BTreeMap::new(),
            retired_order: VecDeque::new(),
            exclusive_locks: BTreeMap::new(),
            pool_allocated: BTreeMap::new(),
        }
    }

    /// Construct an actuator pre-populated from a real [`ProbedHostCapacity`] snapshot.
    #[must_use]
    pub fn from_probed(probed: &ProbedHostCapacity, cgroup_root: Option<PathBuf>, initial_epoch: u64) -> Self {
        let mut pool_quotas = BTreeMap::new();
        for pool in &probed.offer.pools {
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
            pool_quotas.insert(pool.id.clone(), PoolQuota {
                pool_id: pool.id.clone(),
                kind: pool.kind,
                total: pool.allocatable,
                is_exclusive,
                device_path,
                accelerator_kind,
                device_index,
            });
        }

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
        let mut vulkan_icd_by_kind = BTreeMap::new();
        for dev in &probed.inventory.accelerators {
            match dev.kind {
                AcceleratorKind::AmdRocmVulkanGpu => {
                    if arch.starts_with("x86_64") {
                        vulkan_icd_by_kind.insert(
                            AcceleratorKind::AmdRocmVulkanGpu,
                            String::from("/run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json"),
                        );
                    } else if arch.starts_with("aarch64") {
                        vulkan_icd_by_kind.insert(
                            AcceleratorKind::AmdRocmVulkanGpu,
                            String::from("/run/opengl-driver/share/vulkan/icd.d/radeon_icd.aarch64.json"),
                        );
                    }
                }
                AcceleratorKind::AppleG14dGpu => {
                    if arch.starts_with("aarch64") {
                        vulkan_icd_by_kind.insert(
                            AcceleratorKind::AppleG14dGpu,
                            String::from("/run/opengl-driver/share/vulkan/icd.d/asahi_icd.aarch64.json"),
                        );
                    }
                }
                AcceleratorKind::TenstorrentBlackhole | AcceleratorKind::AmdXdna2Npu | AcceleratorKind::NvidiaEgpu => {}
            }
        }

        Self::new(ActuatorConfig {
            cgroup_root,
            current_epoch: initial_epoch,
            pool_quotas,
            default_cpu_affinity_mask: p_cores,
            cpu_quota_cores: probed.inventory.cpu.logical_cores.clamp(1, DEFAULT_CPU_QUOTA_CORES),
            vulkan_icd_by_kind,
        })
    }

    /// Current monotonic epoch enforced by the actuator.
    #[must_use]
    pub const fn current_epoch(&self) -> u64 {
        self.config.current_epoch
    }

    /// Number of currently active reservations.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Number of retained retired release records (capped at [`MAX_ITEMS`]).
    #[must_use]
    pub fn retired_count(&self) -> usize {
        self.retired_releases.len()
    }

    /// Inspect the active [`ReservationIsolationPlan`] for `allocation_id`, if active.
    #[must_use]
    pub fn active_plan(&self, allocation_id: &str) -> Option<&ReservationIsolationPlan> {
        self.active.get(allocation_id).map(|rec| &rec.plan)
    }

    /// Check whether `resource_key` (pool ID or device path) is currently exclusively locked.
    #[must_use]
    pub fn is_resource_locked(&self, resource_key: &str) -> bool {
        self.exclusive_locks.contains_key(resource_key)
    }

    /// Current allocated quantity on `pool_id`.
    #[must_use]
    pub fn pool_allocated(&self, pool_id: &str) -> u64 {
        self.pool_allocated.get(pool_id).copied().unwrap_or(0)
    }

    /// Advance the actuator's monotonic clock. Rejects backwards jumps fail-closed.
    pub fn advance_clock(&mut self, now_epoch: u64) -> Result<(), BackendIssue> {
        if now_epoch < self.config.current_epoch {
            return Err(BackendIssue {
                message: format!(
                    "non-monotonic epoch {now_epoch} precedes actuator clock {}",
                    self.config.current_epoch
                ),
                has_possible_effect: false,
            });
        }
        self.config.current_epoch = now_epoch;
        Ok(())
    }

    /// Deterministically compute a fail-closed [`ReservationIsolationPlan`] for `allocation`
    /// without mutating actuator state or touching the OS filesystem.
    pub fn plan_isolation(&self, allocation: &Allocation) -> Result<ReservationIsolationPlan, BackendIssue> {
        if allocation.schema != RESERVATION_SCHEMA {
            return Err(refused("invalid reservation schema; expected molten.compute.reservation.v1"));
        }
        if allocation.id.is_empty() || allocation.claims.is_empty() || allocation.claims.len() > MAX_ITEMS {
            return Err(refused("reservation requires non-empty allocation id and bounded non-empty claims"));
        }
        if allocation.valid_until <= self.config.current_epoch {
            return Err(refused(format!(
                "reservation {} lease expired (valid_until={} <= current_epoch={})",
                allocation.id, allocation.valid_until, self.config.current_epoch
            )));
        }

        let cgroup_name = sanitize_cgroup_leaf(&allocation.id)?;
        if self
            .active
            .values()
            .any(|rec| rec.allocation.id != allocation.id && rec.plan.cgroup_name == cgroup_name)
        {
            return Err(refused(format!("cgroup leaf {cgroup_name} collides with another active reservation")));
        }

        let mut seen_pools = BTreeSet::new();
        let mut memory_max: Option<u64> = None;
        let mut hip_devices = BTreeSet::new();
        let mut cuda_devices = BTreeSet::new();
        let mut tt_devices = BTreeSet::new();
        let mut vulkan_icds = BTreeSet::new();
        let mut exclusive_locks = BTreeSet::new();

        for claim in &allocation.claims {
            if !seen_pools.insert(claim.pool_id.as_str()) {
                return Err(refused(format!("duplicate pool_id {} in reservation claims", claim.pool_id)));
            }
            if claim.quantity == 0 {
                return Err(refused(format!("claim for pool {} must have non-zero quantity", claim.pool_id)));
            }
            let Some(quota) = self.config.pool_quotas.get(&claim.pool_id) else {
                return Err(refused(format!("unknown compute pool {}", claim.pool_id)));
            };

            // Unconditionally enforce any active exclusive lock on this device path so a
            // secondary pool (e.g. VRAM) cannot bypass an exclusive chip lock.
            if let Some(dev_path) = &quota.device_path
                && let Some(holder) = self.exclusive_locks.get(dev_path)
                && holder != &allocation.id
            {
                return Err(refused(format!("exclusive device {dev_path} is already locked by allocation {holder}")));
            }

            if quota.is_exclusive {
                if let Some(holder) = self.exclusive_locks.get(&claim.pool_id)
                    && holder != &allocation.id
                {
                    return Err(refused(format!(
                        "exclusive pool {} is already locked by allocation {holder}",
                        claim.pool_id
                    )));
                }
                exclusive_locks.insert(claim.pool_id.clone());
                if let Some(dev_path) = &quota.device_path {
                    if let Some(holder) = self.find_other_device_holder(dev_path, &allocation.id) {
                        return Err(refused(format!(
                            "device {dev_path} already has active non-exclusive claim by allocation {holder}"
                        )));
                    }
                    exclusive_locks.insert(dev_path.clone());
                }
            }

            let currently_used = self.pool_allocated.get(&claim.pool_id).copied().unwrap_or(0);
            let projected = currently_used
                .checked_add(claim.quantity)
                .ok_or_else(|| refused(format!("pool {} capacity arithmetic overflow", claim.pool_id)))?;
            if projected > quota.total {
                return Err(refused(format!(
                    "pool {} oversubscribed: requested {} + active {} > total {}",
                    claim.pool_id, claim.quantity, currently_used, quota.total
                )));
            }

            if matches!(quota.kind, PoolKind::DedicatedMemoryBytes | PoolKind::UnifiedMemoryBytes) {
                let next_mem = memory_max
                    .unwrap_or(0)
                    .checked_add(claim.quantity)
                    .ok_or_else(|| refused("cgroup memory.max arithmetic overflow"))?;
                memory_max = Some(next_mem);
            }

            let idx = quota.device_index.unwrap_or(0);
            match quota.accelerator_kind {
                Some(AcceleratorKind::AmdRocmVulkanGpu) => {
                    hip_devices.insert(idx);
                    if let Some(icd) = self.config.vulkan_icd_by_kind.get(&AcceleratorKind::AmdRocmVulkanGpu) {
                        vulkan_icds.insert(icd.clone());
                    }
                }
                Some(AcceleratorKind::AppleG14dGpu) => {
                    if let Some(icd) = self.config.vulkan_icd_by_kind.get(&AcceleratorKind::AppleG14dGpu) {
                        vulkan_icds.insert(icd.clone());
                    }
                }
                Some(AcceleratorKind::NvidiaEgpu) => {
                    cuda_devices.insert(idx);
                }
                Some(AcceleratorKind::TenstorrentBlackhole) => {
                    tt_devices.insert(idx);
                }
                Some(AcceleratorKind::AmdXdna2Npu) | None => {}
            }
        }

        let mut env_vars = BTreeMap::new();
        if !hip_devices.is_empty() {
            env_vars.insert(String::from("HIP_VISIBLE_DEVICES"), join_u32s(&hip_devices));
        }
        if !cuda_devices.is_empty() {
            env_vars.insert(String::from("CUDA_VISIBLE_DEVICES"), join_u32s(&cuda_devices));
        }
        if !tt_devices.is_empty() {
            env_vars.insert(String::from("TT_VISIBLE_DEVICES"), join_u32s(&tt_devices));
        }
        if !vulkan_icds.is_empty() {
            let joined: Vec<&str> = vulkan_icds.iter().map(String::as_str).collect();
            env_vars.insert(String::from("VK_ICD_FILENAMES"), joined.join(":"));
        }

        let quota_cores = u64::from(self.config.cpu_quota_cores.max(1));
        let cpu_max_us = quota_cores.saturating_mul(CGROUP_PERIOD_US);
        let cgroup_cpu_max = Some(format!("{cpu_max_us} {CGROUP_PERIOD_US}"));

        Ok(ReservationIsolationPlan {
            allocation_id: allocation.id.clone(),
            host_id: allocation.host_id.clone(),
            view_id: allocation.view_id.clone(),
            valid_until: allocation.valid_until,
            cgroup_name,
            cgroup_cpu_max,
            cgroup_memory_max_bytes: memory_max,
            cpu_affinity_mask: self.config.default_cpu_affinity_mask.clone(),
            env_vars,
            exclusive_device_locks: exclusive_locks,
            materialized_cgroup_path: None,
        })
    }

    fn find_other_device_holder(&self, dev_path: &str, excluding_allocation_id: &str) -> Option<String> {
        for (alloc_id, rec) in &self.active {
            if alloc_id == excluding_allocation_id {
                continue;
            }
            for claim in &rec.allocation.claims {
                if self.config.pool_quotas.get(&claim.pool_id).and_then(|q| q.device_path.as_deref()) == Some(dev_path)
                {
                    return Some(alloc_id.clone());
                }
            }
        }
        None
    }

    /// Advance monotonic clock to `now_epoch` and automatically tear down every active reservation
    /// whose `valid_until <= now_epoch`, returning deterministic [`BackendReleaseEvidence`] only
    /// for reservations whose teardown succeeded.
    ///
    /// If cgroup teardown fails for an expired reservation, it remains active and locked so
    /// capacity is never silently recycled while OS isolation still holds resources.
    pub fn reap_expired_reservations(&mut self, now_epoch: u64) -> Vec<BackendReleaseEvidence> {
        if now_epoch > self.config.current_epoch {
            self.config.current_epoch = now_epoch;
        }
        let expired_ids: Vec<String> = self
            .active
            .iter()
            .filter_map(|(id, rec)| {
                if rec.allocation.valid_until <= self.config.current_epoch {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();

        let mut reaped = Vec::with_capacity(expired_ids.len());
        for id in expired_ids {
            if let Ok(evidence) = self.teardown_active(&id, "expired") {
                reaped.push(evidence);
            }
        }
        reaped
    }

    fn teardown_active(&mut self, allocation_id: &str, reason: &str) -> Result<BackendReleaseEvidence, BackendIssue> {
        let cgroup_name = self
            .active
            .get(allocation_id)
            .map(|rec| rec.plan.cgroup_name.clone())
            .ok_or_else(|| refused(format!("unknown allocation {allocation_id} for teardown")))?;

        // Fail closed BEFORE mutating locks or accounting if cgroup v2 teardown fails.
        if let Some(base) = &self.config.cgroup_root
            && let Err(err) = host_fs::teardown_cgroup_v2(base, &cgroup_name)
        {
            return Err(BackendIssue {
                message: format!("failed to tear down cgroup v2 leaf {cgroup_name}: {err}"),
                has_possible_effect: true,
            });
        }

        let Some(rec) = self.active.remove(allocation_id) else {
            return Err(refused(format!("allocation {allocation_id} disappeared before teardown")));
        };
        for lock_key in &rec.plan.exclusive_device_locks {
            if self.exclusive_locks.get(lock_key).map(String::as_str) == Some(allocation_id) {
                let _ = self.exclusive_locks.remove(lock_key);
            }
        }
        for claim in &rec.allocation.claims {
            if let Some(used) = self.pool_allocated.get_mut(&claim.pool_id) {
                *used = used.saturating_sub(claim.quantity);
                if *used == 0 {
                    let _ = self.pool_allocated.remove(&claim.pool_id);
                }
            }
        }
        let evidence = BackendReleaseEvidence {
            allocation_id: rec.allocation.id.clone(),
            owner_generation: rec.allocation.owner_generation,
            backend_ref: format!(
                "live-actuator:rel:{reason}:{}:g{}",
                rec.allocation.id, rec.allocation.owner_generation
            ),
            is_released: true,
            enforcement: EnforcementStrength::BackendFenced,
        };
        self.record_retired_release(rec.allocation.id, evidence.clone());
        Ok(evidence)
    }

    fn record_retired_release(&mut self, allocation_id: String, evidence: BackendReleaseEvidence) {
        if !self.retired_releases.contains_key(&allocation_id) {
            while self.retired_releases.len() >= MAX_ITEMS {
                if let Some(evicted) = self.retired_order.pop_front() {
                    let _ = self.retired_releases.remove(&evicted);
                } else {
                    break;
                }
            }
            self.retired_order.push_back(allocation_id.clone());
        }
        self.retired_releases.insert(allocation_id, evidence);
    }
}

impl ComputeBackendPort for LiveComputeActuator {
    fn activate(&mut self, allocation: &Allocation) -> Result<ActivationEvidence, BackendIssue> {
        if let Some(existing) = self.active.get(&allocation.id) {
            if existing.allocation.owner_generation != allocation.owner_generation {
                return Err(refused(format!(
                    "allocation {} already active under owner generation {}",
                    allocation.id, existing.allocation.owner_generation
                )));
            }
            if existing.allocation.valid_until <= self.config.current_epoch {
                return Err(refused(format!(
                    "existing allocation {} is expired (valid_until={} <= current_epoch={})",
                    allocation.id, existing.allocation.valid_until, self.config.current_epoch
                )));
            }
            if existing.allocation.host_id != allocation.host_id
                || existing.allocation.view_id != allocation.view_id
                || existing.allocation.valid_until != allocation.valid_until
                || existing.allocation.claims != allocation.claims
            {
                return Err(refused(format!(
                    "idempotent re-activation for {} does not match existing reservation",
                    allocation.id
                )));
            }
            return Ok(existing.evidence.clone());
        }

        let mut plan = self.plan_isolation(allocation)?;

        // Pre-verify checked_add for every claimed pool before any side effects.
        let mut next_allocations = Vec::with_capacity(allocation.claims.len());
        for claim in &allocation.claims {
            let current = self.pool_allocated.get(&claim.pool_id).copied().unwrap_or(0);
            let next = current
                .checked_add(claim.quantity)
                .ok_or_else(|| refused(format!("pool {} accounting overflow", claim.pool_id)))?;
            next_allocations.push((claim.pool_id.clone(), next));
        }

        if let Some(base) = &self.config.cgroup_root {
            let path = host_fs::materialize_cgroup_v2(
                base,
                &plan.cgroup_name,
                plan.cgroup_cpu_max.as_deref(),
                plan.cgroup_memory_max_bytes,
            )
            .map_err(|err| BackendIssue {
                message: format!("failed to materialize cgroup v2 directory: {err}"),
                has_possible_effect: false,
            })?;
            plan.materialized_cgroup_path = Some(path);
        }

        for lock_key in &plan.exclusive_device_locks {
            self.exclusive_locks.insert(lock_key.clone(), allocation.id.clone());
        }
        for (pool_id, next_total) in next_allocations {
            self.pool_allocated.insert(pool_id, next_total);
        }

        let evidence = ActivationEvidence {
            allocation_id: allocation.id.clone(),
            owner_generation: allocation.owner_generation,
            backend_ref: format!("live-actuator:act:{}:g{}", allocation.id, allocation.owner_generation),
            is_active: true,
            enforcement: EnforcementStrength::BackendFenced,
        };
        self.active.insert(allocation.id.clone(), ActiveRecord {
            allocation: allocation.clone(),
            evidence: evidence.clone(),
            plan,
        });
        Ok(evidence)
    }

    fn release(&mut self, allocation: &Allocation) -> Result<BackendReleaseEvidence, BackendIssue> {
        if let Some(existing) = self.active.get(&allocation.id) {
            if existing.allocation.owner_generation != allocation.owner_generation {
                return Err(refused(format!(
                    "release owner_generation {} does not match active generation {}",
                    allocation.owner_generation, existing.allocation.owner_generation
                )));
            }
            return self.teardown_active(&allocation.id, "explicit");
        }
        if let Some(retired) = self.retired_releases.get(&allocation.id)
            && retired.owner_generation == allocation.owner_generation
        {
            return Ok(retired.clone());
        }
        Err(refused(format!("unknown allocation {} for release", allocation.id)))
    }

    fn observe_activation(&mut self, allocation: &Allocation) -> Result<Option<ActivationEvidence>, BackendIssue> {
        Ok(self
            .active
            .get(&allocation.id)
            .filter(|rec| rec.allocation.owner_generation == allocation.owner_generation)
            .map(|rec| rec.evidence.clone()))
    }

    fn observe_release(&mut self, allocation: &Allocation) -> Result<Option<BackendReleaseEvidence>, BackendIssue> {
        Ok(self
            .retired_releases
            .get(&allocation.id)
            .filter(|ev| ev.owner_generation == allocation.owner_generation)
            .cloned())
    }
}

fn refused(message: impl Into<String>) -> BackendIssue {
    BackendIssue {
        message: message.into(),
        has_possible_effect: false,
    }
}

fn parse_trailing_index(id: &str) -> Option<u32> {
    id.rsplit('-').next().and_then(|s| s.parse::<u32>().ok())
}

fn join_u32s(values: &BTreeSet<u32>) -> String {
    let mut out = String::new();
    for (idx, &val) in values.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(&mut out, "{val}");
    }
    out
}

/// Produce a deterministic, collision-resistant cgroup v2 leaf name combining a sanitized prefix
/// with a 16-hex-character BLAKE3 digest suffix of the full `allocation_id`.
fn sanitize_cgroup_leaf(allocation_id: &str) -> Result<String, BackendIssue> {
    let hash_ref = molten_preserves_shell::canonical_hash(&molten_preserves_shell::string(allocation_id))
        .map_err(|err| refused(format!("failed to hash allocation id for cgroup leaf: {err}")))?;
    let hex_suffix = hash_ref
        .strip_prefix("blake3:")
        .unwrap_or(&hash_ref)
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(16)
        .collect::<String>();

    let mut leaf = String::from("aspen-");
    for ch in allocation_id.chars() {
        if leaf.len() >= 96 {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            leaf.push(ch);
        } else {
            leaf.push('_');
        }
    }
    leaf.push('-');
    leaf.push_str(&hex_suffix);
    Ok(leaf)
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

#[cfg(test)]
mod tests {
    use molten_core::compute_capacity::AllocationKind;
    use molten_core::compute_capacity::Claim;
    use molten_core::compute_capacity::Granularity;
    use molten_core::compute_capacity::ReservationStatus;

    use super::*;
    use crate::live_probe::DrmCardSnapshot;
    use crate::live_probe::HostSysfsSnapshot;
    use crate::live_probe::NvidiaGpuSnapshot;
    use crate::live_probe::ProbeConfig;
    use crate::live_probe::TenstorrentChipSnapshot;
    use crate::live_probe::probe_from_snapshot;

    fn sample_allocation(id: &str, view_id: &str, claims: Vec<Claim>, valid_until: u64) -> Allocation {
        Allocation {
            schema: String::from(RESERVATION_SCHEMA),
            id: String::from(id),
            host_id: String::from("britton-desktop"),
            host_incarnation: String::from("host-inc-1"),
            device_incarnation: String::from("dev-inc-1"),
            offer_revision: 1,
            topology_generation: 1,
            charge_cursor: 1,
            charge_at: 100,
            valid_until,
            authority_ids: vec![String::from("authority:britton-desktop")],
            view_id: String::from(view_id),
            granularity: Granularity::Chip,
            consumer_id: String::from("consumer-alpha"),
            operation_id: format!("op-{id}"),
            attempt_id: format!("att-{id}"),
            owner_generation: 1,
            grant_ref: String::from("grant-1"),
            claims,
            serving_allocation_id: None,
            kind: AllocationKind::Execution,
            status: ReservationStatus::Intent,
            enforcement: EnforcementStrength::LogicalFenceOnly,
            activation_backend_ref: None,
        }
    }

    fn probed_hybrid_host() -> ProbedHostCapacity {
        let snap = HostSysfsSnapshot {
            host_id: String::from("britton-desktop"),
            architecture: String::from("x86_64-linux"),
            meminfo: String::from(
                "MemTotal:       67108864 kB\nMemAvailable:   33554432 kB\nMemFree:        16777216 kB\n",
            ),
            cpuinfo: String::from("processor\t: 0\nmodel name\t: AMD Ryzen 9 9950X3D\nflags\t\t: avx512f\n"),
            has_kfd: true,
            drm_cards: vec![DrmCardSnapshot {
                card_name: String::from("card0"),
                render_node: Some(String::from("/dev/dri/renderD128")),
                vendor_hex: Some(String::from("0x1002")),
                device_hex: Some(String::from("0x1586")),
                vram_total_bytes: Some(8 * 1024 * 1024 * 1024),
                vram_used_bytes: Some(0),
                gtt_total_bytes: Some(8 * 1024 * 1024 * 1024),
                gtt_used_bytes: Some(0),
                driver_name: Some(String::from("amdgpu")),
                compatible: None,
                kfd_gfx_target: Some(String::from("gfx1151")),
            }],
            tenstorrent_chips: vec![
                TenstorrentChipSnapshot {
                    index: 0,
                    device_path: String::from("/dev/tenstorrent/0"),
                    vendor_hex: Some(String::from("0x1e52")),
                    device_hex: Some(String::from("0xb140")),
                    card_type: Some(String::from("p150a")),
                },
                TenstorrentChipSnapshot {
                    index: 1,
                    device_path: String::from("/dev/tenstorrent/1"),
                    vendor_hex: Some(String::from("0x1e52")),
                    device_hex: Some(String::from("0xb140")),
                    card_type: Some(String::from("p150a")),
                },
            ],
            nvidia_gpus: vec![NvidiaGpuSnapshot {
                index: 0,
                device_path: String::from("/dev/nvidia0"),
                information_text: Some(String::from("Model: \t\t NVIDIA GeForce RTX 5080\n")),
                vram_total_bytes: Some(16 * 1024 * 1024 * 1024),
            }],
            ..HostSysfsSnapshot::default()
        };
        probe_from_snapshot(&snap, &ProbeConfig::new("authority:britton-desktop"), 1, 100).expect("probe")
    }

    #[test]
    fn actuator_rejects_exclusive_chip_double_booking_and_sets_device_env_vars() {
        let probed = probed_hybrid_host();
        let mut actuator = LiveComputeActuator::from_probed(&probed, None, 100);

        let a1 = sample_allocation(
            "alloc-tt-1",
            "view:tenstorrent-0",
            vec![Claim {
                pool_id: String::from("pool:tenstorrent-0"),
                quantity: 1,
            }],
            200,
        );
        let ev = actuator.activate(&a1).expect("first chip activation");
        assert!(ev.is_active);
        assert_eq!(ev.enforcement, EnforcementStrength::BackendFenced);
        assert!(actuator.is_resource_locked("pool:tenstorrent-0"));
        assert!(actuator.is_resource_locked("/dev/tenstorrent/0"));

        let plan = actuator.active_plan("alloc-tt-1").expect("active plan");
        assert_eq!(plan.env_vars.get("TT_VISIBLE_DEVICES").map(String::as_str), Some("0"));
        assert!(plan.to_json_string().contains("\"TT_VISIBLE_DEVICES\":\"0\""));

        // Second allocation attempting to double-book chip 0 MUST fail closed with no effect.
        let a2 = sample_allocation(
            "alloc-tt-2",
            "view:tenstorrent-0",
            vec![Claim {
                pool_id: String::from("pool:tenstorrent-0"),
                quantity: 1,
            }],
            200,
        );
        let err = actuator.activate(&a2).expect_err("double-book must be rejected");
        assert!(!err.has_possible_effect);
        assert!(err.message.contains("already locked"));

        // Chip 1 is still free and can be booked independently.
        let a3 = sample_allocation(
            "alloc-tt-3",
            "view:tenstorrent-1",
            vec![Claim {
                pool_id: String::from("pool:tenstorrent-1"),
                quantity: 1,
            }],
            200,
        );
        actuator.activate(&a3).expect("second chip succeeds");
        assert_eq!(
            actuator
                .active_plan("alloc-tt-3")
                .expect("plan 3")
                .env_vars
                .get("TT_VISIBLE_DEVICES")
                .map(String::as_str),
            Some("1")
        );
    }

    #[test]
    fn actuator_rejects_duplicate_pool_claims_and_exclusive_device_bypass() {
        let probed = probed_hybrid_host();
        let mut actuator = LiveComputeActuator::from_probed(&probed, None, 100);
        let gib = 1024 * 1024 * 1024_u64;

        // B1: Duplicate pool_id claims in a single allocation MUST fail closed.
        let dup = sample_allocation(
            "alloc-dup",
            "view:amd-gpu-0",
            vec![
                Claim {
                    pool_id: String::from("pool:amd-gpu-0-memory"),
                    quantity: 10 * gib,
                },
                Claim {
                    pool_id: String::from("pool:amd-gpu-0-memory"),
                    quantity: 10 * gib,
                },
            ],
            200,
        );
        let dup_err = actuator.activate(&dup).expect_err("duplicate pool_id denied");
        assert!(!dup_err.has_possible_effect);
        assert!(dup_err.message.contains("duplicate pool_id"));

        // B4: Locking nvidia-0 chip MUST block a second reservation from claiming nvidia-0-vram!
        let nv_chip = sample_allocation(
            "alloc-nv-chip",
            "view:nvidia-0",
            vec![Claim {
                pool_id: String::from("pool:nvidia-0-chip"),
                quantity: 1,
            }],
            200,
        );
        actuator.activate(&nv_chip).expect("lock nvidia-0 chip");
        let nv_vram_bypass = sample_allocation(
            "alloc-nv-vram-bypass",
            "view:nvidia-0",
            vec![Claim {
                pool_id: String::from("pool:nvidia-0-vram"),
                quantity: 4 * gib,
            }],
            200,
        );
        let bypass_err = actuator
            .activate(&nv_vram_bypass)
            .expect_err("vram claim must not bypass exclusive /dev/nvidia0 lock");
        assert!(!bypass_err.has_possible_effect);
        assert!(bypass_err.message.contains("already locked"));
    }

    #[test]
    fn actuator_rejects_vram_oversubscription_stale_leases_and_mismatched_re_activation() {
        let probed = probed_hybrid_host();
        let mut actuator = LiveComputeActuator::from_probed(&probed, None, 100);

        let gib = 1024 * 1024 * 1024_u64;
        let a1 = sample_allocation(
            "alloc-gpu-1",
            "view:amd-gpu-0",
            vec![Claim {
                pool_id: String::from("pool:amd-gpu-0-memory"),
                quantity: 10 * gib,
            }],
            200,
        );
        let ev1 = actuator.activate(&a1).expect("first 10 GiB");
        // Identical unexpired re-activation is idempotent.
        assert_eq!(actuator.activate(&a1).expect("idempotent re-activate"), ev1);

        // Mutated claims on same allocation_id/generation MUST fail closed.
        let mut mutated = a1.clone();
        mutated.claims[0].quantity = 2 * gib;
        assert!(actuator.activate(&mutated).is_err());

        // Advancing clock past valid_until makes idempotent re-activation fail closed.
        actuator.advance_clock(200).expect("advance clock");
        assert!(actuator.activate(&a1).is_err());

        // Backwards clock jump rejected fail-closed.
        assert!(actuator.advance_clock(199).is_err());
    }

    #[test]
    fn actuator_materializes_cgroup_v2_and_fails_closed_on_teardown_failure() {
        let probed = probed_hybrid_host();
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut actuator = LiveComputeActuator::from_probed(&probed, Some(tmp.path().to_path_buf()), 100);

        // B3: Distinct allocation IDs that sanitize to the same prefix produce distinct cgroup leaves.
        let a_slash = sample_allocation(
            "alloc/a",
            "view:tenstorrent-0",
            vec![Claim {
                pool_id: String::from("pool:tenstorrent-0"),
                quantity: 1,
            }],
            150,
        );
        let a_colon = sample_allocation(
            "alloc:a",
            "view:tenstorrent-1",
            vec![Claim {
                pool_id: String::from("pool:tenstorrent-1"),
                quantity: 1,
            }],
            150,
        );
        actuator.activate(&a_slash).expect("activate slash");
        actuator.activate(&a_colon).expect("activate colon");
        let leaf_slash = actuator.active_plan("alloc/a").expect("plan 1").cgroup_name.clone();
        let leaf_colon = actuator.active_plan("alloc:a").expect("plan 2").cgroup_name.clone();
        assert_ne!(leaf_slash, leaf_colon, "BLAKE3 suffix prevents cgroup leaf collision");

        // B2: Blocking teardown (e.g. non-empty cgroup leaf) MUST fail closed and keep lock held!
        let cgroup_dir = actuator
            .active_plan("alloc/a")
            .expect("plan")
            .materialized_cgroup_path
            .clone()
            .expect("cgroup path");
        std::fs::write(cgroup_dir.join("cgroup.procs"), b"9999\n").expect("simulate live proc");

        let rel_err = actuator.release(&a_slash).expect_err("release must fail when teardown fails");
        assert!(rel_err.has_possible_effect);
        assert!(actuator.is_resource_locked("pool:tenstorrent-0"), "lock must remain held");

        // Reaping at expiry must also leave the blocked reservation active & locked while reaping the clean
        // one.
        let reaped = actuator.reap_expired_reservations(150);
        assert_eq!(reaped.len(), 1);
        assert_eq!(reaped[0].allocation_id, "alloc:a");
        assert_eq!(actuator.active_count(), 1);
        assert!(actuator.is_resource_locked("pool:tenstorrent-0"));

        // Once the live process exits (extra file removed), reaping tears down cleanly.
        std::fs::remove_file(cgroup_dir.join("cgroup.procs")).expect("clear proc");
        let reaped2 = actuator.reap_expired_reservations(151);
        assert_eq!(reaped2.len(), 1);
        assert_eq!(reaped2[0].allocation_id, "alloc/a");
        assert_eq!(actuator.active_count(), 0);
        assert!(!actuator.is_resource_locked("pool:tenstorrent-0"));
        assert!(!cgroup_dir.exists());
    }

    #[test]
    fn actuator_uses_arch_appropriate_vulkan_icd_for_apple_silicon_and_bounds_retired_releases() {
        // B4: Apple Silicon G14D on aarch64-linux must use Asahi ICD, never x86_64 radeon ICD.
        let snap = HostSysfsSnapshot {
            host_id: String::from("britton-mac-pro"),
            architecture: String::from("aarch64-linux"),
            meminfo: String::from("MemTotal: 196608000 kB\nMemAvailable: 163840000 kB\n"),
            device_tree_compatible: Some(String::from("apple,j180d apple,t6022 apple,arm-platform")),
            drm_cards: vec![DrmCardSnapshot {
                card_name: String::from("card0"),
                render_node: Some(String::from("/dev/dri/renderD128")),
                vendor_hex: None,
                device_hex: None,
                vram_total_bytes: None,
                vram_used_bytes: None,
                gtt_total_bytes: None,
                gtt_used_bytes: None,
                driver_name: Some(String::from("asahi")),
                compatible: Some(String::from("apple,agx-t6022")),
                kfd_gfx_target: None,
            }],
            ..HostSysfsSnapshot::default()
        };
        let probed = probe_from_snapshot(&snap, &ProbeConfig::new("authority:mac"), 1, 100).expect("mac probe");
        let mut actuator = LiveComputeActuator::from_probed(&probed, None, 100);
        let alloc = sample_allocation(
            "alloc-apple-gpu",
            "view:apple-gpu-0",
            vec![Claim {
                pool_id: String::from("pool:apple-gpu-0-memory"),
                quantity: 1024 * 1024 * 1024,
            }],
            200,
        );
        actuator.activate(&alloc).expect("activate apple gpu");
        let icd = actuator
            .active_plan("alloc-apple-gpu")
            .expect("plan")
            .env_vars
            .get("VK_ICD_FILENAMES")
            .expect("asahi icd");
        assert!(icd.contains("asahi_icd.aarch64.json"));
        assert!(!icd.contains("radeon_icd.x86_64.json"));

        // B4: retired_releases is strictly bounded to MAX_ITEMS via FIFO eviction.
        for i in 0..(MAX_ITEMS + 10) {
            let a = sample_allocation(
                &format!("alloc-ret-{i}"),
                "view:host-cpu-ram",
                vec![Claim {
                    pool_id: String::from("pool:host-ram"),
                    quantity: 1024,
                }],
                500,
            );
            actuator.activate(&a).expect("activate");
            actuator.release(&a).expect("release");
        }
        assert_eq!(actuator.retired_count(), MAX_ITEMS);
    }
}
