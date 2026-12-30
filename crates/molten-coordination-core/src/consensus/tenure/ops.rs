use alloc::borrow::ToOwned;

impl crate::consensus::ReplicatedCoordinationState {
    fn lease_entry(
        &self,
        kind: super::ExclusiveLeaseKind,
        key: &str,
    ) -> Option<(&str, crate::consensus::types::RaftFenceToken, u64)> {
        match kind {
            super::ExclusiveLeaseKind::Lock => {
                self.locks.get(key).map(|entry| (entry.owner.as_str(), entry.fence, entry.lease_expires_tick))
            }
            super::ExclusiveLeaseKind::Election => {
                self.elections.get(key).map(|entry| (entry.leader.as_str(), entry.fence, entry.lease_expires_tick))
            }
        }
    }

    fn live_other_lease_count(&self, kind: super::ExclusiveLeaseKind, key: &str, now_tick: u64) -> usize {
        match kind {
            super::ExclusiveLeaseKind::Lock => self
                .locks
                .iter()
                .filter(|(existing_key, entry)| existing_key.as_str() != key && entry.lease_expires_tick > now_tick)
                .count(),
            super::ExclusiveLeaseKind::Election => self
                .elections
                .iter()
                .filter(|(existing_key, entry)| existing_key.as_str() != key && entry.lease_expires_tick > now_tick)
                .count(),
        }
    }

    fn validate_active_lease(
        &self,
        check: &ActiveCheck<'_>,
    ) -> Result<(), crate::consensus::fault::ReplicatedCoordinationError> {
        let Some((existing_holder, existing_fence, lease_expires_tick)) = self.lease_entry(check.kind, check.key)
        else {
            return Err(check.kind.not_held(check.key.to_owned()));
        };
        if lease_expires_tick <= check.cutoff_tick {
            return Err(check.kind.not_held(check.key.to_owned()));
        }
        if existing_fence != check.fence {
            return Err(crate::consensus::fault::ReplicatedCoordinationError::StaleFenceToken {
                resource: check.resource.to_owned(),
                expected: existing_fence,
                presented: check.fence,
            });
        }
        if existing_holder != check.holder {
            return Err(crate::consensus::fault::ReplicatedCoordinationError::OwnerMismatch {
                expected: existing_holder.to_owned(),
                presented: check.holder.to_owned(),
            });
        }
        Ok(())
    }

    pub(in crate::consensus) fn apply_acquire_exclusive_lease(
        &mut self,
        kind: super::ExclusiveLeaseKind,
        params: super::ExclusiveLeaseAcquire,
    ) -> Result<
        crate::consensus::types::ReplicatedCoordinationOutcome,
        crate::consensus::fault::ReplicatedCoordinationError,
    > {
        let super::ExclusiveLeaseAcquire {
            log_index,
            term,
            key,
            holder,
            lease_ticks,
            now_tick,
        } = params;
        crate::consensus::fencing::require_non_empty(&key, kind.key_field())?;
        crate::consensus::fencing::require_non_empty(&holder, kind.acquire_holder_field())?;
        if lease_ticks == 0 {
            return Err(crate::consensus::fault::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(crate::consensus::fault::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()))?;

        if let Some((existing_holder, _, existing_expiry)) = self.lease_entry(kind, &key)
            && existing_expiry > now_tick
        {
            return Err(kind.held_by_other(key, existing_holder.to_owned(), existing_expiry));
        }
        if self.live_other_lease_count(kind, &key, now_tick) >= crate::consensus::MAX_REPLICATED_RESOURCES {
            return Err(crate::consensus::fault::ReplicatedCoordinationError::CapacityExceeded(kind.capacity_label()));
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq
            .checked_add(1)
            .ok_or(crate::consensus::fault::ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = kind.resource_key(&key);
        let fence = self.mint_fence(&resource, log_index, term)?;
        match kind {
            super::ExclusiveLeaseKind::Lock => {
                self.locks.insert(key.clone(), crate::consensus::types::ReplicatedLockEntry {
                    owner: holder.clone(),
                    fence,
                    lease_expires_tick,
                });
            }
            super::ExclusiveLeaseKind::Election => {
                self.elections.insert(key.clone(), crate::consensus::types::ReplicatedLeaderEntry {
                    leader: holder.clone(),
                    fence,
                    lease_expires_tick,
                });
            }
        }
        Ok(kind.granted(key, holder, fence, lease_expires_tick))
    }

    pub(in crate::consensus) fn apply_renew_exclusive_lease(
        &mut self,
        kind: super::ExclusiveLeaseKind,
        params: super::ExclusiveLeaseRenew,
    ) -> Result<
        crate::consensus::types::ReplicatedCoordinationOutcome,
        crate::consensus::fault::ReplicatedCoordinationError,
    > {
        let super::ExclusiveLeaseRenew {
            key,
            holder,
            fence,
            lease_ticks,
            now_tick,
        } = params;
        crate::consensus::fencing::require_non_empty(&key, kind.key_field())?;
        crate::consensus::fencing::require_non_empty(&holder, kind.holder_field())?;
        if lease_ticks == 0 {
            return Err(crate::consensus::fault::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(crate::consensus::fault::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()))?;

        let resource = kind.resource_key(&key);
        self.check_exact_hwm(&resource, fence)?;
        self.validate_active_lease(&ActiveCheck {
            kind,
            key: &key,
            holder: &holder,
            fence,
            cutoff_tick: now_tick,
            resource: &resource,
        })?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);
        match kind {
            super::ExclusiveLeaseKind::Lock => {
                if let Some(live) = self.locks.get_mut(&key) {
                    live.lease_expires_tick = lease_expires_tick;
                }
            }
            super::ExclusiveLeaseKind::Election => {
                if let Some(live) = self.elections.get_mut(&key) {
                    live.lease_expires_tick = lease_expires_tick;
                }
            }
        }
        Ok(kind.granted(key, holder, fence, lease_expires_tick))
    }

    pub(in crate::consensus) fn apply_release_exclusive_lease(
        &mut self,
        kind: super::ExclusiveLeaseKind,
        key: alloc::string::String,
        holder: alloc::string::String,
        fence: crate::consensus::types::RaftFenceToken,
    ) -> Result<
        crate::consensus::types::ReplicatedCoordinationOutcome,
        crate::consensus::fault::ReplicatedCoordinationError,
    > {
        crate::consensus::fencing::require_non_empty(&key, kind.key_field())?;
        crate::consensus::fencing::require_non_empty(&holder, kind.holder_field())?;
        let resource = kind.resource_key(&key);
        self.check_exact_hwm(&resource, fence)?;
        self.validate_active_lease(&ActiveCheck {
            kind,
            key: &key,
            holder: &holder,
            fence,
            cutoff_tick: self.logical_tick,
            resource: &resource,
        })?;

        match kind {
            super::ExclusiveLeaseKind::Lock => {
                self.locks.remove(&key);
            }
            super::ExclusiveLeaseKind::Election => {
                self.elections.remove(&key);
            }
        }
        Ok(kind.released(key, holder, fence))
    }
}

struct ActiveCheck<'a> {
    kind: super::ExclusiveLeaseKind,
    key: &'a str,
    holder: &'a str,
    fence: crate::consensus::types::RaftFenceToken,
    cutoff_tick: u64,
    resource: &'a str,
}
