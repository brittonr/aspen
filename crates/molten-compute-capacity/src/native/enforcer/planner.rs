//! Pure fail-closed isolation planning for [`super::LiveHostActuator`].

#[derive(Default)]
struct IsolationAccumulator {
    memory_max: Option<u64>,
    hip_devices: std::collections::BTreeSet<u32>,
    cuda_devices: std::collections::BTreeSet<u32>,
    tt_devices: std::collections::BTreeSet<u32>,
    vulkan_icds: std::collections::BTreeSet<String>,
    exclusive_locks: std::collections::BTreeSet<String>,
}

impl IsolationAccumulator {
    fn into_env_vars(
        self,
    ) -> (Option<u64>, std::collections::BTreeMap<String, String>, std::collections::BTreeSet<String>) {
        let mut env_vars = std::collections::BTreeMap::new();
        if !self.hip_devices.is_empty() {
            env_vars.insert(String::from("HIP_VISIBLE_DEVICES"), join_u32s(&self.hip_devices));
        }
        if !self.cuda_devices.is_empty() {
            env_vars.insert(String::from("CUDA_VISIBLE_DEVICES"), join_u32s(&self.cuda_devices));
        }
        if !self.tt_devices.is_empty() {
            env_vars.insert(String::from("TT_VISIBLE_DEVICES"), join_u32s(&self.tt_devices));
        }
        if !self.vulkan_icds.is_empty() {
            let joined: Vec<&str> = self.vulkan_icds.iter().map(String::as_str).collect();
            env_vars.insert(String::from("VK_ICD_FILENAMES"), joined.join(":"));
        }
        (self.memory_max, env_vars, self.exclusive_locks)
    }
}

struct ClaimLockTarget<'a> {
    allocation_id: &'a str,
    pool_id: &'a str,
}

struct DeviceHolderQuery<'a> {
    dev_path: &'a str,
    excluding_allocation_id: &'a str,
}

impl super::LiveHostActuator {
    /// Deterministically compute a fail-closed [`ReservationIsolationPlan`] for `allocation`
    /// without mutating actuator state or touching the OS filesystem.
    pub fn plan_isolation(
        &self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<super::types::ReservationIsolationPlan, crate::ports::BackendIssue> {
        let cgroup_name = self.validate_allocation_envelope(allocation)?;
        let mut seen_pools = std::collections::BTreeSet::new();
        let mut acc = IsolationAccumulator::default();
        for claim in &allocation.claims {
            self.plan_single_claim(&allocation.id, claim, &mut seen_pools, &mut acc)?;
        }
        let (cgroup_memory_max_bytes, env_vars, exclusive_device_locks) = acc.into_env_vars();
        let quota_cores = u64::from(self.config.cpu_quota_cores.max(1));
        let cpu_max_us = quota_cores.saturating_mul(super::CGROUP_PERIOD_US);
        let cgroup_cpu_max = Some(format!("{cpu_max_us} {}", super::CGROUP_PERIOD_US));
        debug_assert_eq!(seen_pools.len(), allocation.claims.len());
        debug_assert!(cpu_max_us >= super::CGROUP_PERIOD_US);

        Ok(super::types::ReservationIsolationPlan {
            allocation_id: allocation.id.clone(),
            host_id: allocation.host_id.clone(),
            view_id: allocation.view_id.clone(),
            valid_until: allocation.valid_until,
            cgroup_name,
            cgroup_cpu_max,
            cgroup_memory_max_bytes,
            cpu_affinity_mask: self.config.default_cpu_affinity_mask.clone(),
            env_vars,
            exclusive_device_locks,
            materialized_cgroup_path: None,
        })
    }

    fn validate_allocation_envelope(
        &self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<String, crate::ports::BackendIssue> {
        if allocation.schema != molten_core::compute_capacity::RESERVATION_SCHEMA {
            return Err(super::refused("invalid reservation schema; expected molten.compute.reservation.v1"));
        }
        if allocation.id.is_empty()
            || allocation.claims.is_empty()
            || allocation.claims.len() > molten_core::compute_capacity::MAX_ITEMS
        {
            return Err(super::refused("reservation requires non-empty allocation id and bounded non-empty claims"));
        }
        if allocation.valid_until <= self.config.current_epoch {
            return Err(super::refused(format!(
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
            return Err(super::refused(format!("cgroup leaf {cgroup_name} collides with another active reservation")));
        }
        debug_assert!(allocation.valid_until > self.config.current_epoch);
        debug_assert!(!cgroup_name.is_empty());
        Ok(cgroup_name)
    }

    fn plan_single_claim<'a>(
        &self,
        allocation_id: &str,
        claim: &'a molten_core::compute_capacity::Claim,
        seen_pools: &mut std::collections::BTreeSet<&'a str>,
        acc: &mut IsolationAccumulator,
    ) -> Result<(), crate::ports::BackendIssue> {
        if !seen_pools.insert(claim.pool_id.as_str()) {
            return Err(super::refused(format!("duplicate pool_id {} in reservation claims", claim.pool_id)));
        }
        if claim.quantity == 0 {
            return Err(super::refused(format!("claim for pool {} must have non-zero quantity", claim.pool_id)));
        }
        let Some(quota) = self.config.pool_quotas.get(&claim.pool_id) else {
            return Err(super::refused(format!("unknown compute pool {}", claim.pool_id)));
        };
        self.check_claim_locks(
            ClaimLockTarget {
                allocation_id,
                pool_id: &claim.pool_id,
            },
            quota,
            &mut acc.exclusive_locks,
        )?;
        let currently_used = self.pool_allocated.get(&claim.pool_id).copied().unwrap_or(0);
        let projected = currently_used
            .checked_add(claim.quantity)
            .ok_or_else(|| super::refused(format!("pool {} capacity arithmetic overflow", claim.pool_id)))?;
        if projected > quota.total {
            return Err(super::refused(format!(
                "pool {} oversubscribed: requested {} + active {} > total {}",
                claim.pool_id, claim.quantity, currently_used, quota.total
            )));
        }
        if matches!(
            quota.kind,
            molten_core::compute_capacity::PoolKind::DedicatedMemoryBytes
                | molten_core::compute_capacity::PoolKind::UnifiedMemoryBytes
        ) {
            let next_mem = acc
                .memory_max
                .unwrap_or(0)
                .checked_add(claim.quantity)
                .ok_or_else(|| super::refused("cgroup memory.max arithmetic overflow"))?;
            acc.memory_max = Some(next_mem);
        }
        self.record_accelerator_visibility(quota, acc);
        debug_assert!(claim.quantity > 0);
        debug_assert!(projected <= quota.total);
        Ok(())
    }

    fn check_claim_locks(
        &self,
        target: ClaimLockTarget<'_>,
        quota: &super::types::PoolQuota,
        exclusive_locks: &mut std::collections::BTreeSet<String>,
    ) -> Result<(), crate::ports::BackendIssue> {
        let ClaimLockTarget { allocation_id, pool_id } = target;
        // Unconditionally enforce any active exclusive lock on this device path so a
        // secondary pool (e.g. VRAM) cannot bypass an exclusive chip lock.
        if let Some(dev_path) = &quota.device_path
            && let Some(holder) = self.exclusive_locks.get(dev_path)
            && holder != allocation_id
        {
            return Err(super::refused(format!(
                "exclusive device {dev_path} is already locked by allocation {holder}"
            )));
        }
        if !quota.is_exclusive {
            return Ok(());
        }
        if let Some(holder) = self.exclusive_locks.get(pool_id)
            && holder != allocation_id
        {
            return Err(super::refused(format!("exclusive pool {pool_id} is already locked by allocation {holder}")));
        }
        exclusive_locks.insert(pool_id.to_owned());
        if let Some(dev_path) = &quota.device_path {
            if let Some(holder) = self.find_other_device_holder(DeviceHolderQuery {
                dev_path,
                excluding_allocation_id: allocation_id,
            }) {
                return Err(super::refused(format!(
                    "device {dev_path} already has active non-exclusive claim by allocation {holder}"
                )));
            }
            exclusive_locks.insert(dev_path.clone());
        }
        debug_assert!(quota.is_exclusive);
        debug_assert!(exclusive_locks.contains(pool_id));
        Ok(())
    }

    fn record_accelerator_visibility(&self, quota: &super::types::PoolQuota, acc: &mut IsolationAccumulator) {
        let idx = quota.device_index.unwrap_or(0);
        debug_assert!(quota.total > 0);
        debug_assert_eq!(idx, quota.device_index.unwrap_or(0));
        match quota.accelerator_kind {
            Some(crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu) => {
                acc.hip_devices.insert(idx);
                if let Some(icd) =
                    self.config.vulkan_icd_by_kind.get(&crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu)
                {
                    acc.vulkan_icds.insert(icd.clone());
                }
            }
            Some(crate::live_probe::AcceleratorKind::AppleG14dGpu) => {
                if let Some(icd) = self.config.vulkan_icd_by_kind.get(&crate::live_probe::AcceleratorKind::AppleG14dGpu)
                {
                    acc.vulkan_icds.insert(icd.clone());
                }
            }
            Some(crate::live_probe::AcceleratorKind::NvidiaEgpu) => {
                acc.cuda_devices.insert(idx);
            }
            Some(crate::live_probe::AcceleratorKind::TenstorrentBlackhole) => {
                acc.tt_devices.insert(idx);
            }
            Some(crate::live_probe::AcceleratorKind::AmdXdna2Npu) | None => {}
        }
    }

    fn find_other_device_holder(&self, query: DeviceHolderQuery<'_>) -> Option<String> {
        for (alloc_id, rec) in &self.active {
            if alloc_id == query.excluding_allocation_id {
                continue;
            }
            for claim in &rec.allocation.claims {
                if self.config.pool_quotas.get(&claim.pool_id).and_then(|q| q.device_path.as_deref())
                    == Some(query.dev_path)
                {
                    return Some(alloc_id.clone());
                }
            }
        }
        None
    }
}

fn join_u32s(values: &std::collections::BTreeSet<u32>) -> String {
    let mut out = String::new();
    for (idx, &val) in values.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        match std::fmt::Write::write_fmt(&mut out, format_args!("{val}")) {
            Ok(()) | Err(std::fmt::Error) => {}
        }
    }
    out
}

/// Produce a deterministic, collision-resistant cgroup v2 leaf name combining a sanitized prefix
/// with a 16-hex-character BLAKE3 digest suffix of the full `allocation_id`.
fn sanitize_cgroup_leaf(allocation_id: &str) -> Result<String, crate::ports::BackendIssue> {
    let hash_ref = molten_preserves_shell::canonical_hash(&molten_preserves_shell::string(allocation_id))
        .map_err(|err| super::refused(format!("failed to hash allocation id for cgroup leaf: {err}")))?;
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
    debug_assert!(leaf.starts_with("aspen-"));
    debug_assert!(hex_suffix.len() <= 16);
    Ok(leaf)
}
