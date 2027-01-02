/// Monotonically fenced lease parameters for claiming, renewing, or completing a due slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotLeaseRequest<'a> {
    pub schedule_id: &'a str,
    pub slot_epoch: u64,
    pub holder_node: &'a str,
    pub fence_term: u64,
    pub fence_index: u64,
    pub now_tick: u64,
}

impl super::DurableScheduleLedger {
    /// Claim `(schedule_id, slot_epoch)` with monotonic Raft fence `(fence_term, fence_index)`.
    ///
    /// - Rejects duplicate execution if `(schedule_id, slot_epoch)` already completed.
    /// - Rejects off-cadence or already-skipped slots.
    /// - Rejects stale/equal `(fence_term, fence_index)`.
    /// - Rejects concurrent claim races while an unexpired claim holds the slot.
    /// - Automatically takes over when a previous holder's lease has expired (`<= now_tick`).
    pub fn claim_slot(
        &mut self,
        request: SlotLeaseRequest<'_>,
    ) -> Result<super::ScheduleTriggerClaim, super::DurableScheduleError> {
        let SlotLeaseRequest {
            schedule_id,
            slot_epoch,
            holder_node,
            fence_term,
            fence_index,
            now_tick,
        } = request;
        if holder_node.trim().is_empty() {
            return Err(super::DurableScheduleError::InvalidSchedule("holder_node must not be empty".into()));
        }
        self.check_tick_monotonic(now_tick)?;
        if self.completed_slots.contains_key(&(schedule_id.to_owned(), slot_epoch)) {
            return Err(super::DurableScheduleError::SlotAlreadyCompleted {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
            });
        }
        if slot_epoch > now_tick {
            return Err(super::DurableScheduleError::SlotNotDue {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
                now_tick,
            });
        }
        let schedule = self
            .schedules
            .get(schedule_id)
            .ok_or_else(|| super::DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        let (lease_until_tick, next_attempt) = validate_slot_claim(schedule, request)?;
        self.logical_tick = now_tick;
        let claim = super::ScheduleTriggerClaim {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            fence_term,
            fence_index,
            holder_node: holder_node.to_owned(),
            claimed_at_tick: now_tick,
            lease_until_tick,
            attempt: next_attempt,
        };
        if let Some(schedule) = self.schedules.get_mut(schedule_id) {
            schedule.fence_term = fence_term;
            schedule.fence_index = fence_index;
            schedule.active_claim = Some(claim.clone());
            schedule.pending_takeover_slot = None;
        }
        debug_assert!(claim.lease_until_tick >= now_tick);
        debug_assert!(claim.attempt >= 1);
        Ok(claim)
    }

    /// Renew an active lease for `(schedule_id, slot_epoch)` held by `holder_node`.
    pub fn renew_claim(
        &mut self,
        request: SlotLeaseRequest<'_>,
    ) -> Result<super::ScheduleTriggerClaim, super::DurableScheduleError> {
        let SlotLeaseRequest {
            schedule_id,
            slot_epoch,
            now_tick,
            ..
        } = request;
        self.check_tick_monotonic(now_tick)?;
        let schedule = self
            .schedules
            .get(schedule_id)
            .ok_or_else(|| super::DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        let lease_until_tick = now_tick
            .checked_add(schedule.lease_ttl_ticks)
            .ok_or_else(|| super::DurableScheduleError::InvalidSchedule("lease_until_tick overflow".into()))?;
        verify_active_claim(schedule, request)?;

        self.logical_tick = now_tick;
        let schedule = self
            .schedules
            .get_mut(schedule_id)
            .ok_or_else(|| super::DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        let claim = schedule.active_claim.as_mut().ok_or_else(|| super::DurableScheduleError::NoActiveClaim {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
        })?;
        claim.lease_until_tick = lease_until_tick;
        debug_assert_eq!(claim.slot_epoch, slot_epoch);
        debug_assert!(claim.lease_until_tick >= now_tick);
        Ok(claim.clone())
    }

    /// Complete `(schedule_id, slot_epoch)` idempotently (at-most-once), enforcing exact fence,
    /// holder identity, and unexpired lease.
    pub fn complete_slot(
        &mut self,
        request: SlotLeaseRequest<'_>,
        receipt_ref: Option<String>,
    ) -> Result<super::CompletedSlotReceipt, super::DurableScheduleError> {
        let SlotLeaseRequest {
            schedule_id,
            slot_epoch,
            holder_node,
            fence_term,
            fence_index,
            now_tick,
        } = request;
        self.check_tick_monotonic(now_tick)?;
        let key = (schedule_id.to_owned(), slot_epoch);
        if self.completed_slots.contains_key(&key) {
            return Err(super::DurableScheduleError::SlotAlreadyCompleted {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
            });
        }

        let schedule = self
            .schedules
            .get(schedule_id)
            .ok_or_else(|| super::DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        verify_active_claim(schedule, request)?;

        self.logical_tick = now_tick;
        if let Some(schedule) = self.schedules.get_mut(schedule_id) {
            schedule.active_claim = None;
            schedule.pending_takeover_slot = None;
            schedule.last_completed_slot = Some(slot_epoch);
            schedule.last_receipt_ref = receipt_ref.clone();
            if let Some(next_slot) = schedule.cadence.next_slot_after(slot_epoch) {
                schedule.next_due_tick = next_slot;
            }
        }

        let receipt = super::CompletedSlotReceipt {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            fence_term,
            fence_index,
            completed_by_node: holder_node.to_owned(),
            completed_at_tick: now_tick,
            receipt_ref,
        };
        self.completed_slots.insert(key, receipt.clone());
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert!(self.completed_slots.contains_key(&(schedule_id.to_owned(), slot_epoch)));
        Ok(receipt)
    }
}

fn validate_slot_claim(
    schedule: &super::DurableScheduleV1,
    request: SlotLeaseRequest<'_>,
) -> Result<(u64, u64), super::DurableScheduleError> {
    let SlotLeaseRequest {
        schedule_id,
        slot_epoch,
        fence_term,
        fence_index,
        now_tick,
        ..
    } = request;
    if !schedule.enabled {
        return Err(super::DurableScheduleError::ScheduleDisabled(schedule_id.to_owned()));
    }
    if schedule.cadence.latest_slot_at_or_before(slot_epoch) != Some(slot_epoch) {
        return Err(super::DurableScheduleError::InvalidSchedule(format!(
            "slot {slot_epoch} does not align with cadence for schedule `{schedule_id}`"
        )));
    }
    let is_takeover_slot = schedule.pending_takeover_slot == Some(slot_epoch)
        || schedule
            .active_claim
            .as_ref()
            .is_some_and(|existing| existing.slot_epoch == slot_epoch && existing.lease_until_tick <= now_tick);
    if !is_takeover_slot && slot_epoch < schedule.next_due_tick {
        return Err(super::DurableScheduleError::SlotNotDue {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            now_tick,
        });
    }
    let lease_until_tick = now_tick
        .checked_add(schedule.lease_ttl_ticks)
        .ok_or_else(|| super::DurableScheduleError::InvalidSchedule("lease_until_tick overflow".into()))?;
    let presented_fence = (fence_term, fence_index);
    let current_fence = (schedule.fence_term, schedule.fence_index);
    if presented_fence <= current_fence {
        return Err(super::DurableScheduleError::StaleFenceToken {
            schedule_id: schedule_id.to_owned(),
            required: current_fence,
            presented: presented_fence,
        });
    }
    let mut next_attempt = 1u64;
    if let Some(existing) = schedule.active_claim.as_ref() {
        if existing.lease_until_tick > now_tick {
            return Err(super::DurableScheduleError::AlreadyClaimed {
                schedule_id: schedule_id.to_owned(),
                slot_epoch: existing.slot_epoch,
                holder_node: existing.holder_node.clone(),
                lease_until_tick: existing.lease_until_tick,
            });
        }
        if existing.slot_epoch == slot_epoch {
            next_attempt = existing.attempt.saturating_add(1);
        }
    } else if schedule.pending_takeover_slot == Some(slot_epoch) {
        next_attempt = 2;
    }
    debug_assert!(lease_until_tick >= now_tick);
    debug_assert!(next_attempt >= 1);
    Ok((lease_until_tick, next_attempt))
}

fn verify_active_claim<'a>(
    schedule: &'a super::DurableScheduleV1,
    request: SlotLeaseRequest<'_>,
) -> Result<&'a super::ScheduleTriggerClaim, super::DurableScheduleError> {
    let SlotLeaseRequest {
        schedule_id,
        slot_epoch,
        holder_node,
        fence_term,
        fence_index,
        now_tick,
    } = request;
    let required = (schedule.fence_term, schedule.fence_index);
    let presented = (fence_term, fence_index);
    if presented < required {
        return Err(super::DurableScheduleError::StaleFenceToken {
            schedule_id: schedule_id.to_owned(),
            required,
            presented,
        });
    }
    let Some(claim) = schedule.active_claim.as_ref() else {
        return Err(super::DurableScheduleError::NoActiveClaim {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
        });
    };
    if claim.slot_epoch != slot_epoch || (claim.fence_term, claim.fence_index) != presented {
        return Err(super::DurableScheduleError::StaleFenceToken {
            schedule_id: schedule_id.to_owned(),
            required: (claim.fence_term, claim.fence_index),
            presented,
        });
    }
    if claim.holder_node != holder_node {
        return Err(super::DurableScheduleError::HolderMismatch {
            schedule_id: schedule_id.to_owned(),
            expected: claim.holder_node.clone(),
            presented: holder_node.to_owned(),
        });
    }
    if now_tick >= claim.lease_until_tick {
        return Err(super::DurableScheduleError::LeaseExpired {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            lease_until_tick: claim.lease_until_tick,
            now_tick,
        });
    }
    debug_assert_eq!(claim.holder_node, holder_node);
    debug_assert!(now_tick < claim.lease_until_tick);
    Ok(claim)
}
