//! Deterministic Raft-fenced job ownership state machine (`#![no_std]` + `alloc`).

use alloc::borrow::ToOwned;

/// Deterministic Raft-fenced job ownership state machine (`#![no_std]` + `alloc`).
#[derive(Debug)]
#[derive(Clone)]
#[derive(Default)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FencedJobOwnershipRegistry {
    logical_tick: u64,
    jobs: alloc::collections::BTreeMap<alloc::string::String, super::FencedJobClaim>,
    high_water_fence: alloc::collections::BTreeMap<alloc::string::String, super::JobFenceToken>,
}

/// Parameters for claiming a job via [`FencedJobOwnershipRegistry::claim_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobClaimRequest<'a> {
    pub job_ref: &'a str,
    pub owner_node: &'a str,
    pub worker_session: &'a str,
    pub fence: super::JobFenceToken,
    pub lease_ticks: u64,
    pub now_tick: u64,
}

impl FencedJobOwnershipRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn job(&self, job_ref: &str) -> Option<&super::FencedJobClaim> {
        self.jobs.get(job_ref)
    }

    pub fn high_water_fence(&self, job_ref: &str) -> Option<super::JobFenceToken> {
        self.high_water_fence.get(job_ref).copied()
    }

    /// Register a new job in the [`JobOwnershipPhase::Queued`] state.
    pub fn register_job(&mut self, job_ref: &str) -> Result<(), super::JobFenceError> {
        require_non_empty(job_ref, "job_ref")?;
        if self.jobs.contains_key(job_ref) {
            return Err(super::JobFenceError::JobAlreadyRegistered(job_ref.to_owned()));
        }
        self.jobs.insert(job_ref.to_owned(), super::FencedJobClaim {
            job_ref: job_ref.to_owned(),
            owner_node: None,
            worker_session: None,
            fence: super::JobFenceToken::ZERO,
            lease_until_tick: 0,
            phase: super::JobOwnershipPhase::Queued,
            attempt: 0,
            last_receipt_ref: None,
            last_diagnostic: None,
        });
        Ok(())
    }

    /// Claim a queued, failed, or lease-expired job with a strictly monotonic Raft `fence`.
    pub fn claim_job(&mut self, request: JobClaimRequest<'_>) -> Result<&super::FencedJobClaim, super::JobFenceError> {
        let JobClaimRequest {
            job_ref,
            owner_node,
            worker_session,
            fence,
            lease_ticks,
            now_tick,
        } = request;
        require_non_empty(job_ref, "job_ref")?;
        require_non_empty(owner_node, "owner_node")?;
        require_non_empty(worker_session, "worker_session")?;
        if lease_ticks == 0 {
            return Err(super::JobFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_until_tick =
            now_tick.checked_add(lease_ticks).ok_or(super::JobFenceError::EmptyField("lease_ticks"))?;

        if let Some(&hwm) = self.high_water_fence.get(job_ref)
            && fence <= hwm
        {
            return Err(super::JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        if fence == super::JobFenceToken::ZERO {
            return Err(super::JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: super::JobFenceToken::ZERO,
                presented: fence,
            });
        }

        let entry = self.jobs.get(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        if entry.phase.is_terminal() {
            return Err(super::JobFenceError::JobTerminal {
                job_ref: job_ref.to_owned(),
                phase: entry.phase,
            });
        }
        if matches!(entry.phase, super::JobOwnershipPhase::Claimed | super::JobOwnershipPhase::Running)
            && entry.lease_until_tick > now_tick
        {
            return Err(super::JobFenceError::AlreadyHeld {
                job_ref: job_ref.to_owned(),
                holder_node: entry.owner_node.clone().unwrap_or_default(),
                lease_until_tick: entry.lease_until_tick,
            });
        }

        self.logical_tick = now_tick;
        self.high_water_fence.insert(job_ref.to_owned(), fence);
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.owner_node = Some(owner_node.to_owned());
        entry.worker_session = Some(worker_session.to_owned());
        entry.fence = fence;
        entry.lease_until_tick = lease_until_tick;
        entry.phase = super::JobOwnershipPhase::Claimed;
        entry.attempt = entry.attempt.saturating_add(1);
        Ok(entry)
    }

    /// Transition a claimed job to [`JobOwnershipPhase::Running`]; enforces active fence & lease.
    pub fn start_job(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: super::JobFenceToken,
        now_tick: u64,
    ) -> Result<&super::FencedJobClaim, super::JobFenceError> {
        self.check_tick_monotonic(now_tick)?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        let current_phase =
            self.jobs.get(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?.phase;
        if current_phase != super::JobOwnershipPhase::Claimed {
            return Err(super::JobFenceError::InvalidPhaseTransition {
                job_ref: job_ref.to_owned(),
                from: current_phase,
                to: super::JobOwnershipPhase::Running,
            });
        }
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.phase = super::JobOwnershipPhase::Running;
        Ok(entry)
    }

    /// Renew an active claim/running lease; enforces matching fence token and owner.
    pub fn renew_claim(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: super::JobFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<&super::FencedJobClaim, super::JobFenceError> {
        if lease_ticks == 0 {
            return Err(super::JobFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_until_tick =
            now_tick.checked_add(lease_ticks).ok_or(super::JobFenceError::EmptyField("lease_ticks"))?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.lease_until_tick = lease_until_tick;
        Ok(entry)
    }

    /// Complete a fenced job with its canonical `receipt_ref`.
    ///
    /// Rejects any stale leader/worker whose `fence` does not match the active high-water fence or
    /// whose lease has expired.
    pub fn complete_job(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: super::JobFenceToken,
        receipt_ref: &str,
        now_tick: u64,
    ) -> Result<&super::FencedJobClaim, super::JobFenceError> {
        require_non_empty(receipt_ref, "receipt_ref")?;
        self.check_tick_monotonic(now_tick)?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        let current_phase =
            self.jobs.get(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?.phase;
        if !matches!(current_phase, super::JobOwnershipPhase::Claimed | super::JobOwnershipPhase::Running) {
            return Err(super::JobFenceError::InvalidPhaseTransition {
                job_ref: job_ref.to_owned(),
                from: current_phase,
                to: super::JobOwnershipPhase::Completed,
            });
        }
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.phase = super::JobOwnershipPhase::Completed;
        entry.last_receipt_ref = Some(receipt_ref.to_owned());
        Ok(entry)
    }

    /// Mark a fenced job failed (eligible for retry with a strictly higher fence token).
    pub fn fail_job(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: super::JobFenceToken,
        diagnostic: &str,
        now_tick: u64,
    ) -> Result<&super::FencedJobClaim, super::JobFenceError> {
        require_non_empty(diagnostic, "diagnostic")?;
        self.check_tick_monotonic(now_tick)?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.phase = super::JobOwnershipPhase::Failed;
        entry.owner_node = None;
        entry.worker_session = None;
        entry.lease_until_tick = 0;
        entry.last_diagnostic = Some(diagnostic.to_owned());
        Ok(entry)
    }

    /// Reclaim all active claims whose lease expired at or before `now_tick`, returning them to
    /// [`JobOwnershipPhase::Queued`] in deterministic sorted `job_ref` order while preserving the
    /// high-water fence so evicted holders can never mutate or complete the job.
    pub fn reclaim_expired(
        &mut self,
        now_tick: u64,
    ) -> Result<alloc::vec::Vec<alloc::string::String>, super::JobFenceError> {
        self.check_tick_monotonic(now_tick)?;
        self.logical_tick = now_tick;
        let mut reclaimed = alloc::vec::Vec::with_capacity(self.jobs.len());
        for (job_ref, entry) in &mut self.jobs {
            if matches!(entry.phase, super::JobOwnershipPhase::Claimed | super::JobOwnershipPhase::Running)
                && entry.lease_until_tick <= now_tick
            {
                entry.phase = super::JobOwnershipPhase::Queued;
                entry.owner_node = None;
                entry.worker_session = None;
                entry.lease_until_tick = 0;
                reclaimed.push(job_ref.clone());
            }
        }
        Ok(reclaimed)
    }

    fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), super::JobFenceError> {
        if now_tick < self.logical_tick {
            return Err(super::JobFenceError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }

    fn verify_active_holder(
        &self,
        job_ref: &str,
        owner_node: &str,
        fence: super::JobFenceToken,
        now_tick: u64,
    ) -> Result<(), super::JobFenceError> {
        let entry = self.jobs.get(job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(job_ref.to_owned()))?;
        if entry.phase.is_terminal() {
            return Err(super::JobFenceError::JobTerminal {
                job_ref: job_ref.to_owned(),
                phase: entry.phase,
            });
        }
        if let Some(&hwm) = self.high_water_fence.get(job_ref)
            && fence < hwm
        {
            return Err(super::JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        let Some(current_owner) = entry.owner_node.as_deref() else {
            return Err(super::JobFenceError::NotClaimed(job_ref.to_owned()));
        };
        if entry.fence != fence {
            return Err(super::JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: entry.fence,
                presented: fence,
            });
        }
        if current_owner != owner_node {
            return Err(super::JobFenceError::OwnerMismatch {
                job_ref: job_ref.to_owned(),
                expected: current_owner.to_owned(),
                presented: owner_node.to_owned(),
            });
        }
        if now_tick >= entry.lease_until_tick {
            return Err(super::JobFenceError::LeaseExpired {
                job_ref: job_ref.to_owned(),
                lease_until_tick: entry.lease_until_tick,
                now_tick,
            });
        }
        Ok(())
    }
}

fn require_non_empty(value: &str, field: &'static str) -> Result<(), super::JobFenceError> {
    if value.trim().is_empty() {
        return Err(super::JobFenceError::EmptyField(field));
    }
    Ok(())
}
