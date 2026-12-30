//! Pure fail-closed isolation planning for [`super::LiveComputeActuator`].

impl super::LiveComputeActuator {
    /// Deterministically compute a fail-closed [`ReservationIsolationPlan`] for `allocation`
    /// without mutating actuator state or touching the OS filesystem.
    pub fn plan_isolation(
        &self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<super::types::ReservationIsolationPlan, crate::ports::BackendIssue> {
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

        let mut seen_pools = std::collections::BTreeSet::new();
        let mut memory_max: Option<u64> = None;
        let mut hip_devices = std::collections::BTreeSet::new();
        let mut cuda_devices = std::collections::BTreeSet::new();
        let mut tt_devices = std::collections::BTreeSet::new();
        let mut vulkan_icds = std::collections::BTreeSet::new();
        let mut exclusive_locks = std::collections::BTreeSet::new();

        for claim in &allocation.claims {
            if !seen_pools.insert(claim.pool_id.as_str()) {
                return Err(super::refused(format!("duplicate pool_id {} in reservation claims", claim.pool_id)));
            }
            if claim.quantity == 0 {
                return Err(super::refused(format!("claim for pool {} must have non-zero quantity", claim.pool_id)));
            }
            let Some(quota) = self.config.pool_quotas.get(&claim.pool_id) else {
                return Err(super::refused(format!("unknown compute pool {}", claim.pool_id)));
            };

            // Unconditionally enforce any active exclusive lock on this device path so a
            // secondary pool (e.g. VRAM) cannot bypass an exclusive chip lock.
            if let Some(dev_path) = &quota.device_path
                && let Some(holder) = self.exclusive_locks.get(dev_path)
                && holder != &allocation.id
            {
                return Err(super::refused(format!(
                    "exclusive device {dev_path} is already locked by allocation {holder}"
                )));
            }

            if quota.is_exclusive {
                if let Some(holder) = self.exclusive_locks.get(&claim.pool_id)
                    && holder != &allocation.id
                {
                    return Err(super::refused(format!(
                        "exclusive pool {} is already locked by allocation {holder}",
                        claim.pool_id
                    )));
                }
                exclusive_locks.insert(claim.pool_id.clone());
                if let Some(dev_path) = &quota.device_path {
                    if let Some(holder) = self.find_other_device_holder(dev_path, &allocation.id) {
                        return Err(super::refused(format!(
                            "device {dev_path} already has active non-exclusive claim by allocation {holder}"
                        )));
                    }
                    exclusive_locks.insert(dev_path.clone());
                }
            }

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
                let next_mem = memory_max
                    .unwrap_or(0)
                    .checked_add(claim.quantity)
                    .ok_or_else(|| super::refused("cgroup memory.max arithmetic overflow"))?;
                memory_max = Some(next_mem);
            }

            let idx = quota.device_index.unwrap_or(0);
            match quota.accelerator_kind {
                Some(crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu) => {
                    hip_devices.insert(idx);
                    if let Some(icd) =
                        self.config.vulkan_icd_by_kind.get(&crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu)
                    {
                        vulkan_icds.insert(icd.clone());
                    }
                }
                Some(crate::live_probe::AcceleratorKind::AppleG14dGpu) => {
                    if let Some(icd) =
                        self.config.vulkan_icd_by_kind.get(&crate::live_probe::AcceleratorKind::AppleG14dGpu)
                    {
                        vulkan_icds.insert(icd.clone());
                    }
                }
                Some(crate::live_probe::AcceleratorKind::NvidiaEgpu) => {
                    cuda_devices.insert(idx);
                }
                Some(crate::live_probe::AcceleratorKind::TenstorrentBlackhole) => {
                    tt_devices.insert(idx);
                }
                Some(crate::live_probe::AcceleratorKind::AmdXdna2Npu) | None => {}
            }
        }

        let mut env_vars = std::collections::BTreeMap::new();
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
        let cpu_max_us = quota_cores.saturating_mul(super::CGROUP_PERIOD_US);
        let cgroup_cpu_max = Some(format!("{cpu_max_us} {}", super::CGROUP_PERIOD_US));

        Ok(super::types::ReservationIsolationPlan {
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
}

fn join_u32s(values: &std::collections::BTreeSet<u32>) -> String {
    let mut out = String::new();
    for (idx, &val) in values.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&val.to_string());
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
    Ok(leaf)
}
