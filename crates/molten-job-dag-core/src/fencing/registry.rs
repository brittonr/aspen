//! Deterministic Raft-fenced job ownership state machine (`#![no_std]` + `alloc`).

use alloc::borrow::ToOwned;

use molten_preserves_core::view::*;

/// Active claim holder coordinates `(job_ref, owner_node, fence)` for fenced transitions.
#[derive(Clone, Copy, Debug)]
pub struct FencedHolder<'a> {
    pub job_ref: &'a str,
    pub owner_node: &'a str,
    pub fence: super::ClaimFenceToken,
}

/// Parameters for [`FencedOwnershipTable::renew_claim`].
#[derive(Clone, Copy, Debug)]
pub struct RenewClaimRequest<'a> {
    pub holder: FencedHolder<'a>,
    pub lease_ticks: u64,
    pub now_tick: u64,
}

/// Parameters for [`FencedOwnershipTable::complete_job`].
#[derive(Clone, Copy, Debug)]
pub struct CompleteClaimRequest<'a> {
    pub holder: FencedHolder<'a>,
    pub receipt_ref: &'a str,
    pub now_tick: u64,
}

/// Parameters for [`FencedOwnershipTable::fail_job`].
#[derive(Clone, Copy, Debug)]
pub struct FailClaimRequest<'a> {
    pub holder: FencedHolder<'a>,
    pub diagnostic: &'a str,
    pub now_tick: u64,
}

/// Deterministic Raft-fenced job ownership state machine (`#![no_std]` + `alloc`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FencedOwnershipTable {
    logical_tick: u64,
    jobs: alloc::collections::BTreeMap<alloc::string::String, super::FencedClaim>,
    high_water_fence: alloc::collections::BTreeMap<alloc::string::String, super::ClaimFenceToken>,
}

impl FencedOwnershipTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn job(&self, job_ref: &str) -> Option<&super::FencedClaim> {
        self.jobs.get(job_ref)
    }

    pub fn high_water_fence(&self, job_ref: &str) -> Option<super::ClaimFenceToken> {
        self.high_water_fence.get(job_ref).copied()
    }

    /// Register a new job in the [`OwnershipPhase::Queued`] state.
    pub fn register_job(&mut self, job_ref: &str) -> Result<(), super::ClaimFenceError> {
        super::guards::require_non_empty(job_ref, FieldLabel("job_ref"))?;
        if self.jobs.contains_key(job_ref) {
            return Err(super::ClaimFenceError::JobAlreadyRegistered(job_ref.to_owned()));
        }
        self.jobs.insert(job_ref.to_owned(), super::FencedClaim {
            job_ref: job_ref.to_owned(),
            owner_node: None,
            worker_session: None,
            fence: super::ClaimFenceToken::ZERO,
            lease_until_tick: 0,
            phase: super::OwnershipPhase::Queued,
            attempt: 0,
            last_receipt_ref: None,
            last_diagnostic: None,
        });
        Ok(())
    }

    /// Claim a queued, failed, or lease-expired job with a strictly monotonic Raft `fence`.
    pub fn claim_job(
        &mut self,
        request: super::ClaimRequest<'_>,
    ) -> Result<&super::FencedClaim, super::ClaimFenceError> {
        super::guards::require_non_empty(request.job_ref, FieldLabel("job_ref"))?;
        super::guards::require_non_empty(request.owner_node, FieldLabel("owner_node"))?;
        super::guards::require_non_empty(request.worker_session, FieldLabel("worker_session"))?;
        if request.lease_ticks == 0 {
            return Err(super::ClaimFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick(request.now_tick)?;
        let lease_until_tick = request
            .now_tick
            .checked_add(request.lease_ticks)
            .ok_or(super::ClaimFenceError::EmptyField("lease_ticks"))?;
        super::guards::verify_claim_fence(&self.high_water_fence, request.job_ref, request.fence)?;

        let entry = self
            .jobs
            .get(request.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(request.job_ref.to_owned()))?;
        if entry.phase.is_terminal() {
            return Err(super::ClaimFenceError::JobTerminal {
                job_ref: request.job_ref.to_owned(),
                phase: entry.phase,
            });
        }
        if matches!(entry.phase, super::OwnershipPhase::Claimed | super::OwnershipPhase::Running)
            && entry.lease_until_tick > request.now_tick
        {
            return Err(super::ClaimFenceError::AlreadyHeld {
                job_ref: request.job_ref.to_owned(),
                holder_node: entry.owner_node.clone().unwrap_or_default(),
                lease_until_tick: entry.lease_until_tick,
            });
        }

        self.logical_tick = request.now_tick;
        self.high_water_fence.insert(request.job_ref.to_owned(), request.fence);
        let entry = self
            .jobs
            .get_mut(request.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(request.job_ref.to_owned()))?;
        entry.owner_node = Some(request.owner_node.to_owned());
        entry.worker_session = Some(request.worker_session.to_owned());
        entry.fence = request.fence;
        entry.lease_until_tick = lease_until_tick;
        entry.phase = super::OwnershipPhase::Claimed;
        entry.attempt = entry.attempt.saturating_add(1);
        debug_assert_eq!(entry.phase, super::OwnershipPhase::Claimed);
        debug_assert!(entry.lease_until_tick > request.now_tick);
        Ok(entry)
    }

    /// Transition a claimed job to [`OwnershipPhase::Running`]; enforces active fence & lease.
    pub fn start_job(
        &mut self,
        holder: FencedHolder<'_>,
        now_tick: u64,
    ) -> Result<&super::FencedClaim, super::ClaimFenceError> {
        self.check_tick(now_tick)?;
        self.verify_active(holder, now_tick)?;
        let current_phase = self
            .jobs
            .get(holder.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(holder.job_ref.to_owned()))?
            .phase;
        if current_phase != super::OwnershipPhase::Claimed {
            return Err(super::ClaimFenceError::InvalidPhaseTransition {
                job_ref: holder.job_ref.to_owned(),
                from: current_phase,
                to: super::OwnershipPhase::Running,
            });
        }
        self.logical_tick = now_tick;
        let entry = self
            .jobs
            .get_mut(holder.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(holder.job_ref.to_owned()))?;
        entry.phase = super::OwnershipPhase::Running;
        debug_assert_eq!(entry.phase, super::OwnershipPhase::Running);
        debug_assert_eq!(entry.fence, holder.fence);
        Ok(entry)
    }

    /// Renew an active claim/running lease; enforces matching fence token and owner.
    pub fn renew_claim(
        &mut self,
        request: RenewClaimRequest<'_>,
    ) -> Result<&super::FencedClaim, super::ClaimFenceError> {
        if request.lease_ticks == 0 {
            return Err(super::ClaimFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick(request.now_tick)?;
        let lease_until_tick = request
            .now_tick
            .checked_add(request.lease_ticks)
            .ok_or(super::ClaimFenceError::EmptyField("lease_ticks"))?;
        self.verify_active(request.holder, request.now_tick)?;
        self.logical_tick = request.now_tick;
        let entry = self
            .jobs
            .get_mut(request.holder.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(request.holder.job_ref.to_owned()))?;
        entry.lease_until_tick = lease_until_tick;
        debug_assert_eq!(entry.lease_until_tick, lease_until_tick);
        debug_assert!(entry.lease_until_tick > request.now_tick);
        Ok(entry)
    }

    /// Complete a fenced job with its canonical `receipt_ref`.
    ///
    /// Rejects any stale leader/worker whose `fence` does not match the active high-water fence or
    /// whose lease has expired.
    pub fn complete_job(
        &mut self,
        request: CompleteClaimRequest<'_>,
    ) -> Result<&super::FencedClaim, super::ClaimFenceError> {
        super::guards::require_non_empty(request.receipt_ref, FieldLabel("receipt_ref"))?;
        self.check_tick(request.now_tick)?;
        self.verify_active(request.holder, request.now_tick)?;
        let current_phase = self
            .jobs
            .get(request.holder.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(request.holder.job_ref.to_owned()))?
            .phase;
        if !matches!(current_phase, super::OwnershipPhase::Claimed | super::OwnershipPhase::Running) {
            return Err(super::ClaimFenceError::InvalidPhaseTransition {
                job_ref: request.holder.job_ref.to_owned(),
                from: current_phase,
                to: super::OwnershipPhase::Completed,
            });
        }
        self.logical_tick = request.now_tick;
        let entry = self
            .jobs
            .get_mut(request.holder.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(request.holder.job_ref.to_owned()))?;
        entry.phase = super::OwnershipPhase::Completed;
        entry.last_receipt_ref = Some(request.receipt_ref.to_owned());
        debug_assert_eq!(entry.phase, super::OwnershipPhase::Completed);
        debug_assert!(entry.last_receipt_ref.is_some());
        Ok(entry)
    }

    /// Mark a fenced job failed (eligible for retry with a strictly higher fence token).
    pub fn fail_job(&mut self, request: FailClaimRequest<'_>) -> Result<&super::FencedClaim, super::ClaimFenceError> {
        super::guards::require_non_empty(request.diagnostic, FieldLabel("diagnostic"))?;
        self.check_tick(request.now_tick)?;
        self.verify_active(request.holder, request.now_tick)?;
        self.logical_tick = request.now_tick;
        let entry = self
            .jobs
            .get_mut(request.holder.job_ref)
            .ok_or_else(|| super::ClaimFenceError::JobNotFound(request.holder.job_ref.to_owned()))?;
        entry.phase = super::OwnershipPhase::Failed;
        entry.owner_node = None;
        entry.worker_session = None;
        entry.lease_until_tick = 0;
        entry.last_diagnostic = Some(request.diagnostic.to_owned());
        Ok(entry)
    }

    /// Reclaim all active claims whose lease expired at or before `now_tick`, returning them to
    /// [`OwnershipPhase::Queued`] in deterministic sorted `job_ref` order while preserving the
    /// high-water fence so evicted holders can never mutate or complete the job.
    pub fn reclaim_expired(
        &mut self,
        now_tick: u64,
    ) -> Result<alloc::vec::Vec<alloc::string::String>, super::ClaimFenceError> {
        self.check_tick(now_tick)?;
        self.logical_tick = now_tick;
        let mut reclaimed = alloc::vec::Vec::with_capacity(self.jobs.len());
        for (job_ref, entry) in &mut self.jobs {
            if matches!(entry.phase, super::OwnershipPhase::Claimed | super::OwnershipPhase::Running)
                && entry.lease_until_tick <= now_tick
            {
                entry.phase = super::OwnershipPhase::Queued;
                entry.owner_node = None;
                entry.worker_session = None;
                entry.lease_until_tick = 0;
                reclaimed.push(job_ref.clone());
            }
        }
        Ok(reclaimed)
    }

    fn check_tick(&self, now_tick: u64) -> Result<(), super::ClaimFenceError> {
        super::guards::check_tick_monotonic(super::guards::TickProgress {
            logical_tick: self.logical_tick,
            now_tick,
        })
    }

    fn verify_active(&self, holder: FencedHolder<'_>, now_tick: u64) -> Result<(), super::ClaimFenceError> {
        super::guards::verify_active_holder(&self.jobs, &self.high_water_fence, super::guards::ActiveHolderCheck {
            job_ref: holder.job_ref,
            owner_node: holder.owner_node,
            fence: holder.fence,
            now_tick,
        })
    }
}
