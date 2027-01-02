use alloc::borrow::ToOwned;

fn lease_entry<'a>(
    state: &'a crate::consensus::ReplicatedControlState,
    kind: super::ExclusiveLeaseKind,
    key: &str,
) -> Option<(&'a str, crate::consensus::types::RaftFenceToken, u64)> {
    match kind {
        super::ExclusiveLeaseKind::Lock => {
            state.locks.get(key).map(|entry| (entry.owner.as_str(), entry.fence, entry.lease_expires_tick))
        }
        super::ExclusiveLeaseKind::Election => {
            state.elections.get(key).map(|entry| (entry.leader.as_str(), entry.fence, entry.lease_expires_tick))
        }
    }
}

fn live_other_lease_count(
    state: &crate::consensus::ReplicatedControlState,
    kind: super::ExclusiveLeaseKind,
    key: &str,
    now_tick: u64,
) -> usize {
    match kind {
        super::ExclusiveLeaseKind::Lock => state
            .locks
            .iter()
            .filter(|(existing_key, entry)| existing_key.as_str() != key && entry.lease_expires_tick > now_tick)
            .count(),
        super::ExclusiveLeaseKind::Election => state
            .elections
            .iter()
            .filter(|(existing_key, entry)| existing_key.as_str() != key && entry.lease_expires_tick > now_tick)
            .count(),
    }
}

fn validate_active_lease(
    state: &crate::consensus::ReplicatedControlState,
    check: &ActiveCheck<'_>,
) -> Result<(), crate::consensus::fault::ReplicatedControlError> {
    let Some((existing_holder, existing_fence, lease_expires_tick)) = lease_entry(state, check.kind, check.key) else {
        return Err(check.kind.not_held(check.key.to_owned()));
    };
    if lease_expires_tick <= check.cutoff_tick {
        return Err(check.kind.not_held(check.key.to_owned()));
    }
    if existing_fence != check.fence {
        return Err(crate::consensus::fault::ReplicatedControlError::StaleFenceToken {
            resource: check.resource.to_owned(),
            expected: existing_fence,
            presented: check.fence,
        });
    }
    if existing_holder != check.holder {
        return Err(crate::consensus::fault::ReplicatedControlError::OwnerMismatch {
            expected: existing_holder.to_owned(),
            presented: check.holder.to_owned(),
        });
    }
    debug_assert_eq!(existing_fence, check.fence);
    debug_assert!(lease_expires_tick > check.cutoff_tick);
    Ok(())
}

pub(in crate::consensus) fn apply_acquire_exclusive_lease(
    state: &mut crate::consensus::ReplicatedControlState,
    kind: super::ExclusiveLeaseKind,
    params: super::ExclusiveLeaseAcquire,
) -> Result<crate::consensus::types::ReplicatedControlOutcome, crate::consensus::fault::ReplicatedControlError> {
    let super::ExclusiveLeaseAcquire {
        log_index,
        term,
        key,
        holder,
        lease_ticks,
        now_tick,
    } = params;
    crate::consensus::fencing::require_non_empty(&key, crate::consensus::fencing::FieldName(kind.key_field()))?;
    crate::consensus::fencing::require_non_empty(
        &holder,
        crate::consensus::fencing::FieldName(kind.acquire_holder_field()),
    )?;
    if lease_ticks == 0 {
        return Err(crate::consensus::fault::ReplicatedControlError::InvalidField(kind.lease_ticks_field()));
    }
    state.check_tick_monotonic(now_tick)?;
    let lease_expires_tick = now_tick
        .checked_add(lease_ticks)
        .ok_or(crate::consensus::fault::ReplicatedControlError::InvalidField(kind.lease_ticks_field()))?;

    if let Some((existing_holder, _, existing_expiry)) = lease_entry(state, kind, &key)
        && existing_expiry > now_tick
    {
        return Err(kind.held_by_other(
            super::LeaseOwner {
                key,
                holder: existing_holder.to_owned(),
            },
            existing_expiry,
        ));
    }
    if live_other_lease_count(state, kind, &key, now_tick) >= crate::consensus::MAX_REPLICATED_RESOURCES {
        return Err(crate::consensus::fault::ReplicatedControlError::CapacityExceeded(kind.capacity_label()));
    }
    let next_seq = state.next_fence_sequence.max(1);
    next_seq.checked_add(1).ok_or(crate::consensus::fault::ReplicatedControlError::SequenceOverflow)?;

    state.logical_tick = now_tick;
    state.reap_expired(now_tick);

    let resource = kind.resource_key(&key);
    let fence = state.mint_fence(&resource, crate::consensus::types::LogEntryPosition { log_index, term })?;
    match kind {
        super::ExclusiveLeaseKind::Lock => {
            state.locks.insert(key.clone(), crate::consensus::types::ReplicatedLockEntry {
                owner: holder.clone(),
                fence,
                lease_expires_tick,
            });
        }
        super::ExclusiveLeaseKind::Election => {
            state.elections.insert(key.clone(), crate::consensus::types::ReplicatedLeaderEntry {
                leader: holder.clone(),
                fence,
                lease_expires_tick,
            });
        }
    }
    debug_assert!(lease_expires_tick > now_tick);
    debug_assert_eq!(state.logical_tick, now_tick);
    Ok(kind.granted(super::LeaseOwner { key, holder }, fence, lease_expires_tick))
}

pub(in crate::consensus) fn apply_renew_exclusive_lease(
    state: &mut crate::consensus::ReplicatedControlState,
    kind: super::ExclusiveLeaseKind,
    params: super::ExclusiveLeaseRenew,
) -> Result<crate::consensus::types::ReplicatedControlOutcome, crate::consensus::fault::ReplicatedControlError> {
    let super::ExclusiveLeaseRenew {
        key,
        holder,
        fence,
        lease_ticks,
        now_tick,
    } = params;
    crate::consensus::fencing::require_non_empty(&key, crate::consensus::fencing::FieldName(kind.key_field()))?;
    crate::consensus::fencing::require_non_empty(&holder, crate::consensus::fencing::FieldName(kind.holder_field()))?;
    if lease_ticks == 0 {
        return Err(crate::consensus::fault::ReplicatedControlError::InvalidField(kind.lease_ticks_field()));
    }
    state.check_tick_monotonic(now_tick)?;
    let lease_expires_tick = now_tick
        .checked_add(lease_ticks)
        .ok_or(crate::consensus::fault::ReplicatedControlError::InvalidField(kind.lease_ticks_field()))?;

    let resource = kind.resource_key(&key);
    state.check_exact_hwm(&resource, fence)?;
    validate_active_lease(state, &ActiveCheck {
        kind,
        key: &key,
        holder: &holder,
        fence,
        cutoff_tick: now_tick,
        resource: &resource,
    })?;

    state.logical_tick = now_tick;
    state.reap_expired(now_tick);
    match kind {
        super::ExclusiveLeaseKind::Lock => {
            if let Some(live) = state.locks.get_mut(&key) {
                live.lease_expires_tick = lease_expires_tick;
            }
        }
        super::ExclusiveLeaseKind::Election => {
            if let Some(live) = state.elections.get_mut(&key) {
                live.lease_expires_tick = lease_expires_tick;
            }
        }
    }
    debug_assert!(lease_expires_tick > now_tick);
    debug_assert_eq!(state.logical_tick, now_tick);
    Ok(kind.granted(super::LeaseOwner { key, holder }, fence, lease_expires_tick))
}

pub(in crate::consensus) fn apply_release_exclusive_lease(
    state: &mut crate::consensus::ReplicatedControlState,
    kind: super::ExclusiveLeaseKind,
    owner: super::LeaseOwner,
    fence: crate::consensus::types::RaftFenceToken,
) -> Result<crate::consensus::types::ReplicatedControlOutcome, crate::consensus::fault::ReplicatedControlError> {
    let super::LeaseOwner { key, holder } = owner;
    crate::consensus::fencing::require_non_empty(&key, crate::consensus::fencing::FieldName(kind.key_field()))?;
    crate::consensus::fencing::require_non_empty(&holder, crate::consensus::fencing::FieldName(kind.holder_field()))?;
    let resource = kind.resource_key(&key);
    state.check_exact_hwm(&resource, fence)?;
    validate_active_lease(state, &ActiveCheck {
        kind,
        key: &key,
        holder: &holder,
        fence,
        cutoff_tick: state.logical_tick,
        resource: &resource,
    })?;

    match kind {
        super::ExclusiveLeaseKind::Lock => {
            state.locks.remove(&key);
        }
        super::ExclusiveLeaseKind::Election => {
            state.elections.remove(&key);
        }
    }
    debug_assert!(!key.is_empty());
    debug_assert!(!holder.is_empty());
    Ok(kind.released(super::LeaseOwner { key, holder }, fence))
}

struct ActiveCheck<'a> {
    kind: super::ExclusiveLeaseKind,
    key: &'a str,
    holder: &'a str,
    fence: crate::consensus::types::RaftFenceToken,
    cutoff_tick: u64,
    resource: &'a str,
}
