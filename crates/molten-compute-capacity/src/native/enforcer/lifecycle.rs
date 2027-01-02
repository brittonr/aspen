//! Reservation activation, release, observation, and lease-expiry reaping for
//! [`super::LiveHostActuator`].

use crate::ports::ComputeBackendPort;

struct TeardownTarget<'a> {
    allocation_id: &'a str,
    reason: &'a str,
}

impl super::LiveHostActuator {
    /// Configure the optional cgroup v2 root used during subsequent activation or release calls.
    pub fn set_cgroup_root(&mut self, cgroup_root: Option<std::path::PathBuf>) {
        self.config.cgroup_root = cgroup_root;
    }

    /// Release an active reservation and return both its canonical [`BackendReleaseEvidence`] and
    /// whether a materialized cgroup v2 leaf directory was removed on disk.
    pub fn release_with_cgroup_status(
        &mut self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<(molten_core::compute_capacity::BackendReleaseEvidence, bool), crate::ports::BackendIssue> {
        if let Some(existing) = self.active.get(&allocation.id) {
            if existing.allocation.owner_generation != allocation.owner_generation {
                return Err(super::refused(format!(
                    "release owner_generation {} does not match active generation {}",
                    allocation.owner_generation, existing.allocation.owner_generation
                )));
            }
            debug_assert_eq!(existing.allocation.owner_generation, allocation.owner_generation);
            debug_assert!(!allocation.id.is_empty());
            return self.teardown_active(TeardownTarget {
                allocation_id: &allocation.id,
                reason: "explicit",
            });
        }
        if let Some(retired) = self.retired_releases.get(&allocation.id)
            && retired.owner_generation == allocation.owner_generation
        {
            return Ok((retired.clone(), false));
        }
        Err(super::refused(format!("unknown allocation {} for release", allocation.id)))
    }

    /// Advance monotonic clock to `now_epoch` and automatically tear down every active reservation
    /// whose `valid_until <= now_epoch`, returning deterministic [`BackendReleaseEvidence`] only
    /// for reservations whose teardown succeeded.
    ///
    /// If cgroup teardown fails for an expired reservation, it remains active and locked so
    /// capacity is never silently recycled while OS isolation still holds resources.
    pub fn reap_expired_reservations(
        &mut self,
        now_epoch: u64,
    ) -> Vec<molten_core::compute_capacity::BackendReleaseEvidence> {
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
        for id in &expired_ids {
            if let Ok((evidence, _removed)) = self.teardown_active(TeardownTarget {
                allocation_id: id,
                reason: "expired",
            }) {
                reaped.push(evidence);
            }
        }
        debug_assert!(self.config.current_epoch >= now_epoch);
        debug_assert!(reaped.len() <= expired_ids.len());
        reaped
    }

    fn teardown_active(
        &mut self,
        target: TeardownTarget<'_>,
    ) -> Result<(molten_core::compute_capacity::BackendReleaseEvidence, bool), crate::ports::BackendIssue> {
        let allocation_id = target.allocation_id;
        let reason = target.reason;
        let cgroup_name = self
            .active
            .get(allocation_id)
            .map(|rec| rec.plan.cgroup_name.clone())
            .ok_or_else(|| super::refused(format!("unknown allocation {allocation_id} for teardown")))?;

        // Fail closed BEFORE mutating locks or accounting if cgroup v2 teardown fails.
        let is_cgroup_removed = if let Some(base) = &self.config.cgroup_root {
            molten_node_host::compute_agent::host_fs::teardown_cgroup_v2(base, &cgroup_name).map_err(|err| {
                crate::ports::BackendIssue {
                    message: format!("failed to tear down cgroup v2 leaf {cgroup_name}: {err}"),
                    has_possible_effect: true,
                }
            })?
        } else {
            false
        };

        let Some(rec) = self.active.remove(allocation_id) else {
            return Err(super::refused(format!("allocation {allocation_id} disappeared before teardown")));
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
        let evidence = molten_core::compute_capacity::BackendReleaseEvidence {
            allocation_id: rec.allocation.id.clone(),
            owner_generation: rec.allocation.owner_generation,
            backend_ref: format!(
                "live-actuator:rel:{reason}:{}:g{}",
                rec.allocation.id, rec.allocation.owner_generation
            ),
            is_released: true,
            enforcement: molten_core::compute_capacity::EnforcementStrength::BackendFenced,
        };
        self.record_retired_release(rec.allocation.id, evidence.clone());
        debug_assert!(evidence.is_released);
        debug_assert!(!self.active.contains_key(allocation_id));
        Ok((evidence, is_cgroup_removed))
    }

    fn record_retired_release(
        &mut self,
        allocation_id: String,
        evidence: molten_core::compute_capacity::BackendReleaseEvidence,
    ) {
        if !self.retired_releases.contains_key(&allocation_id) {
            while self.retired_releases.len() >= molten_core::compute_capacity::MAX_ITEMS {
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

impl ComputeBackendPort for super::LiveHostActuator {
    fn activate(
        &mut self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<molten_core::compute_capacity::ActivationEvidence, crate::ports::BackendIssue> {
        if let Some(existing) = self.active.get(&allocation.id) {
            if existing.allocation.owner_generation != allocation.owner_generation {
                return Err(super::refused(format!(
                    "allocation {} already active under owner generation {}",
                    allocation.id, existing.allocation.owner_generation
                )));
            }
            if existing.allocation.valid_until <= self.config.current_epoch {
                return Err(super::refused(format!(
                    "existing allocation {} is expired (valid_until={} <= current_epoch={})",
                    allocation.id, existing.allocation.valid_until, self.config.current_epoch
                )));
            }
            let is_target_match =
                existing.allocation.host_id == allocation.host_id && existing.allocation.view_id == allocation.view_id;
            let is_terms_match = existing.allocation.valid_until == allocation.valid_until
                && existing.allocation.claims == allocation.claims;
            if !is_target_match || !is_terms_match {
                return Err(super::refused(format!(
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
                .ok_or_else(|| super::refused(format!("pool {} accounting overflow", claim.pool_id)))?;
            next_allocations.push((claim.pool_id.clone(), next));
        }

        if let Some(base) = &self.config.cgroup_root {
            let path = molten_node_host::compute_agent::host_fs::materialize_cgroup_v2(
                base,
                &plan.cgroup_name,
                plan.cgroup_cpu_max.as_deref(),
                plan.cgroup_memory_max_bytes,
            )
            .map_err(|err| crate::ports::BackendIssue {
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

        let evidence = molten_core::compute_capacity::ActivationEvidence {
            allocation_id: allocation.id.clone(),
            owner_generation: allocation.owner_generation,
            backend_ref: format!("live-actuator:act:{}:g{}", allocation.id, allocation.owner_generation),
            is_active: true,
            enforcement: molten_core::compute_capacity::EnforcementStrength::BackendFenced,
        };
        self.active.insert(allocation.id.clone(), super::types::ActiveRecord {
            allocation: allocation.clone(),
            evidence: evidence.clone(),
            plan,
        });
        debug_assert!(evidence.is_active);
        debug_assert!(self.active.contains_key(&allocation.id));
        Ok(evidence)
    }

    fn release(
        &mut self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<molten_core::compute_capacity::BackendReleaseEvidence, crate::ports::BackendIssue> {
        self.release_with_cgroup_status(allocation).map(|(evidence, _removed)| evidence)
    }

    fn observe_activation(
        &mut self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<Option<molten_core::compute_capacity::ActivationEvidence>, crate::ports::BackendIssue> {
        Ok(self
            .active
            .get(&allocation.id)
            .filter(|rec| rec.allocation.owner_generation == allocation.owner_generation)
            .map(|rec| rec.evidence.clone()))
    }

    fn observe_release(
        &mut self,
        allocation: &molten_core::compute_capacity::Allocation,
    ) -> Result<Option<molten_core::compute_capacity::BackendReleaseEvidence>, crate::ports::BackendIssue> {
        Ok(self
            .retired_releases
            .get(&allocation.id)
            .filter(|ev| ev.owner_generation == allocation.owner_generation)
            .cloned())
    }
}
