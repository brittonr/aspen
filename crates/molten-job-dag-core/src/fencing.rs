//! Monotonic Raft fence-token ownership and claim transitions for Aspen job DAGs (`#![no_std]`).
//!
//! Ensures every job claim, execution start, lease renewal, failure, and completion carries a
//! strictly monotonic [`JobFenceToken`] `(term, log_index, sequence)`. Stale leaders or workers
//! whose leases have expired or been superseded can NEVER mutate or complete a fenced job.

use alloc::collections::BTreeMap;

use molten_preserves_core::build::optional_ref_value;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const JOB_FENCED_CLAIM_SCHEMA: &str = "aspen.job-dag.fenced-claim.v1";

/// Strictly monotonic Raft fencing token guarding job ownership transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobFenceToken {
    pub term: u64,
    pub log_index: u64,
    pub sequence: u64,
}

impl JobFenceToken {
    pub const ZERO: Self = Self {
        term: 0,
        log_index: 0,
        sequence: 0,
    };

    pub fn to_packed_value(self) -> PackedValue {
        record("job-fence-token-v1", vec![
            u64_value(self.term),
            u64_value(self.log_index),
            u64_value(self.sequence),
        ])
    }
}

/// Lifecycle phase of a fenced job DAG execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JobOwnershipPhase {
    Queued,
    Claimed,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl JobOwnershipPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Claimed => "claimed",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }
}

/// Committed ownership record for a single job DAG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencedJobClaim {
    pub job_ref: String,
    pub owner_node: Option<String>,
    pub worker_session: Option<String>,
    pub fence: JobFenceToken,
    pub lease_until_tick: u64,
    pub phase: JobOwnershipPhase,
    pub attempt: u64,
    pub last_receipt_ref: Option<String>,
    pub last_diagnostic: Option<String>,
}

impl FencedJobClaim {
    /// Canonical packed Preserves representation for evidence and receipt binding.
    pub fn to_packed_value(&self) -> PackedValue {
        record("job-fenced-claim-v1", vec![
            string(JOB_FENCED_CLAIM_SCHEMA),
            record("job", vec![string(&self.job_ref)]),
            record("owner-node", vec![optional_ref_value(self.owner_node.as_deref())]),
            record("worker-session", vec![optional_ref_value(self.worker_session.as_deref())]),
            record("fence", vec![self.fence.to_packed_value()]),
            record("lease-until-tick", vec![u64_value(self.lease_until_tick)]),
            record("phase", vec![string(self.phase.as_str())]),
            record("attempt", vec![u64_value(self.attempt)]),
            record("receipt", vec![optional_ref_value(self.last_receipt_ref.as_deref())]),
        ])
    }
}

/// Typed refusal reasons for fenced job ownership transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobFenceError {
    EmptyField(&'static str),
    JobAlreadyRegistered(String),
    JobNotFound(String),
    JobTerminal {
        job_ref: String,
        phase: JobOwnershipPhase,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    StaleFenceToken {
        job_ref: String,
        high_water: JobFenceToken,
        presented: JobFenceToken,
    },
    AlreadyHeld {
        job_ref: String,
        holder_node: String,
        lease_until_tick: u64,
    },
    NotClaimed(String),
    OwnerMismatch {
        job_ref: String,
        expected: String,
        presented: String,
    },
    LeaseExpired {
        job_ref: String,
        lease_until_tick: u64,
        now_tick: u64,
    },
    InvalidPhaseTransition {
        job_ref: String,
        from: JobOwnershipPhase,
        to: JobOwnershipPhase,
    },
}

impl core::fmt::Display for JobFenceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "job fence field `{field}` must not be empty"),
            Self::JobAlreadyRegistered(job_ref) => write!(formatter, "job `{job_ref}` is already registered"),
            Self::JobNotFound(job_ref) => write!(formatter, "job `{job_ref}` is not registered"),
            Self::JobTerminal { job_ref, phase } => {
                write!(formatter, "job `{job_ref}` is terminal in phase `{}`", phase.as_str())
            }
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::StaleFenceToken {
                job_ref,
                high_water,
                presented,
            } => write!(
                formatter,
                "stale Raft fence token for job `{job_ref}`: presented {presented:?}, required >= {high_water:?}"
            ),
            Self::AlreadyHeld {
                job_ref,
                holder_node,
                lease_until_tick,
            } => write!(formatter, "job `{job_ref}` is actively held by `{holder_node}` until tick {lease_until_tick}"),
            Self::NotClaimed(job_ref) => write!(formatter, "job `{job_ref}` has no active owner claim"),
            Self::OwnerMismatch {
                job_ref,
                expected,
                presented,
            } => write!(formatter, "job `{job_ref}` owner mismatch: expected `{expected}`, presented `{presented}`"),
            Self::LeaseExpired {
                job_ref,
                lease_until_tick,
                now_tick,
            } => write!(formatter, "job `{job_ref}` lease expired at tick {lease_until_tick} (now={now_tick})"),
            Self::InvalidPhaseTransition { job_ref, from, to } => {
                write!(formatter, "invalid phase transition for job `{job_ref}`: {} -> {}", from.as_str(), to.as_str())
            }
        }
    }
}

impl core::error::Error for JobFenceError {}

/// Deterministic Raft-fenced job ownership state machine (`#![no_std]` + `alloc`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FencedJobOwnershipRegistry {
    logical_tick: u64,
    jobs: BTreeMap<String, FencedJobClaim>,
    high_water_fence: BTreeMap<String, JobFenceToken>,
}

impl FencedJobOwnershipRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn job(&self, job_ref: &str) -> Option<&FencedJobClaim> {
        self.jobs.get(job_ref)
    }

    pub fn high_water_fence(&self, job_ref: &str) -> Option<JobFenceToken> {
        self.high_water_fence.get(job_ref).copied()
    }

    /// Register a new job in the [`JobOwnershipPhase::Queued`] state.
    pub fn register_job(&mut self, job_ref: &str) -> Result<(), JobFenceError> {
        require_non_empty(job_ref, "job_ref")?;
        if self.jobs.contains_key(job_ref) {
            return Err(JobFenceError::JobAlreadyRegistered(job_ref.to_owned()));
        }
        self.jobs.insert(job_ref.to_owned(), FencedJobClaim {
            job_ref: job_ref.to_owned(),
            owner_node: None,
            worker_session: None,
            fence: JobFenceToken::ZERO,
            lease_until_tick: 0,
            phase: JobOwnershipPhase::Queued,
            attempt: 0,
            last_receipt_ref: None,
            last_diagnostic: None,
        });
        Ok(())
    }

    /// Claim a queued, failed, or lease-expired job with a strictly monotonic Raft `fence`.
    pub fn claim_job(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        worker_session: &str,
        fence: JobFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<&FencedJobClaim, JobFenceError> {
        require_non_empty(job_ref, "job_ref")?;
        require_non_empty(owner_node, "owner_node")?;
        require_non_empty(worker_session, "worker_session")?;
        if lease_ticks == 0 {
            return Err(JobFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_until_tick = now_tick.checked_add(lease_ticks).ok_or(JobFenceError::EmptyField("lease_ticks"))?;

        if let Some(&hwm) = self.high_water_fence.get(job_ref)
            && fence <= hwm
        {
            return Err(JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        if fence == JobFenceToken::ZERO {
            return Err(JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: JobFenceToken::ZERO,
                presented: fence,
            });
        }

        let entry = self.jobs.get(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
        if entry.phase.is_terminal() {
            return Err(JobFenceError::JobTerminal {
                job_ref: job_ref.to_owned(),
                phase: entry.phase,
            });
        }
        if matches!(entry.phase, JobOwnershipPhase::Claimed | JobOwnershipPhase::Running)
            && entry.lease_until_tick > now_tick
        {
            return Err(JobFenceError::AlreadyHeld {
                job_ref: job_ref.to_owned(),
                holder_node: entry.owner_node.clone().unwrap_or_default(),
                lease_until_tick: entry.lease_until_tick,
            });
        }

        self.logical_tick = now_tick;
        self.high_water_fence.insert(job_ref.to_owned(), fence);
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.owner_node = Some(owner_node.to_owned());
        entry.worker_session = Some(worker_session.to_owned());
        entry.fence = fence;
        entry.lease_until_tick = lease_until_tick;
        entry.phase = JobOwnershipPhase::Claimed;
        entry.attempt = entry.attempt.saturating_add(1);
        Ok(entry)
    }

    /// Transition a claimed job to [`JobOwnershipPhase::Running`]; enforces active fence & lease.
    pub fn start_job(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: JobFenceToken,
        now_tick: u64,
    ) -> Result<&FencedJobClaim, JobFenceError> {
        self.check_tick_monotonic(now_tick)?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        let current_phase = self.jobs.get(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?.phase;
        if current_phase != JobOwnershipPhase::Claimed {
            return Err(JobFenceError::InvalidPhaseTransition {
                job_ref: job_ref.to_owned(),
                from: current_phase,
                to: JobOwnershipPhase::Running,
            });
        }
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.phase = JobOwnershipPhase::Running;
        Ok(entry)
    }

    /// Renew an active claim/running lease; enforces matching fence token and owner.
    pub fn renew_claim(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: JobFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<&FencedJobClaim, JobFenceError> {
        if lease_ticks == 0 {
            return Err(JobFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_until_tick = now_tick.checked_add(lease_ticks).ok_or(JobFenceError::EmptyField("lease_ticks"))?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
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
        fence: JobFenceToken,
        receipt_ref: &str,
        now_tick: u64,
    ) -> Result<&FencedJobClaim, JobFenceError> {
        require_non_empty(receipt_ref, "receipt_ref")?;
        self.check_tick_monotonic(now_tick)?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        let current_phase = self.jobs.get(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?.phase;
        if !matches!(current_phase, JobOwnershipPhase::Claimed | JobOwnershipPhase::Running) {
            return Err(JobFenceError::InvalidPhaseTransition {
                job_ref: job_ref.to_owned(),
                from: current_phase,
                to: JobOwnershipPhase::Completed,
            });
        }
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.phase = JobOwnershipPhase::Completed;
        entry.last_receipt_ref = Some(receipt_ref.to_owned());
        Ok(entry)
    }

    /// Mark a fenced job failed (eligible for retry with a strictly higher fence token).
    pub fn fail_job(
        &mut self,
        job_ref: &str,
        owner_node: &str,
        fence: JobFenceToken,
        diagnostic: &str,
        now_tick: u64,
    ) -> Result<&FencedJobClaim, JobFenceError> {
        require_non_empty(diagnostic, "diagnostic")?;
        self.check_tick_monotonic(now_tick)?;
        self.verify_active_holder(job_ref, owner_node, fence, now_tick)?;
        self.logical_tick = now_tick;
        let entry = self.jobs.get_mut(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
        entry.phase = JobOwnershipPhase::Failed;
        entry.owner_node = None;
        entry.worker_session = None;
        entry.lease_until_tick = 0;
        entry.last_diagnostic = Some(diagnostic.to_owned());
        Ok(entry)
    }

    /// Reclaim all active claims whose lease expired at or before `now_tick`, returning them to
    /// [`JobOwnershipPhase::Queued`] in deterministic sorted `job_ref` order while preserving the
    /// high-water fence so evicted holders can never mutate or complete the job.
    pub fn reclaim_expired(&mut self, now_tick: u64) -> Result<Vec<String>, JobFenceError> {
        self.check_tick_monotonic(now_tick)?;
        self.logical_tick = now_tick;
        let mut reclaimed = Vec::with_capacity(self.jobs.len());
        for (job_ref, entry) in &mut self.jobs {
            if matches!(entry.phase, JobOwnershipPhase::Claimed | JobOwnershipPhase::Running)
                && entry.lease_until_tick <= now_tick
            {
                entry.phase = JobOwnershipPhase::Queued;
                entry.owner_node = None;
                entry.worker_session = None;
                entry.lease_until_tick = 0;
                reclaimed.push(job_ref.clone());
            }
        }
        Ok(reclaimed)
    }

    fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), JobFenceError> {
        if now_tick < self.logical_tick {
            return Err(JobFenceError::TickRegression {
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
        fence: JobFenceToken,
        now_tick: u64,
    ) -> Result<(), JobFenceError> {
        let entry = self.jobs.get(job_ref).ok_or_else(|| JobFenceError::JobNotFound(job_ref.to_owned()))?;
        if entry.phase.is_terminal() {
            return Err(JobFenceError::JobTerminal {
                job_ref: job_ref.to_owned(),
                phase: entry.phase,
            });
        }
        if let Some(&hwm) = self.high_water_fence.get(job_ref)
            && fence < hwm
        {
            return Err(JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        let Some(current_owner) = entry.owner_node.as_deref() else {
            return Err(JobFenceError::NotClaimed(job_ref.to_owned()));
        };
        if entry.fence != fence {
            return Err(JobFenceError::StaleFenceToken {
                job_ref: job_ref.to_owned(),
                high_water: entry.fence,
                presented: fence,
            });
        }
        if current_owner != owner_node {
            return Err(JobFenceError::OwnerMismatch {
                job_ref: job_ref.to_owned(),
                expected: current_owner.to_owned(),
                presented: owner_node.to_owned(),
            });
        }
        if now_tick >= entry.lease_until_tick {
            return Err(JobFenceError::LeaseExpired {
                job_ref: job_ref.to_owned(),
                lease_until_tick: entry.lease_until_tick,
                now_tick,
            });
        }
        Ok(())
    }
}

fn require_non_empty(value: &str, field: &'static str) -> Result<(), JobFenceError> {
    if value.trim().is_empty() {
        return Err(JobFenceError::EmptyField(field));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fenced_job_registry_rejects_stale_worker_after_failover_and_reclaim() {
        let mut reg = FencedJobOwnershipRegistry::new();
        reg.register_job("blake3:job-01").expect("register job");

        let fence1 = JobFenceToken {
            term: 1,
            log_index: 10,
            sequence: 1,
        };
        let fence2 = JobFenceToken {
            term: 2,
            log_index: 14,
            sequence: 2,
        };

        let c1 = reg.claim_job("blake3:job-01", "worker-a", "sess-a", fence1, 25, 100).expect("worker-a claims job");
        assert_eq!(c1.attempt, 1);
        assert_eq!(c1.lease_until_tick, 125);
        reg.start_job("blake3:job-01", "worker-a", fence1, 102).expect("worker-a starts");

        // Concurrent claim before lease expiry fails.
        assert!(matches!(
            reg.claim_job("blake3:job-01", "worker-b", "sess-b", fence2, 25, 115),
            Err(JobFenceError::AlreadyHeld { .. })
        ));

        // Lease expires at tick 125 -> reclaim returns job to Queued while preserving high-water fence.
        let reclaimed = reg.reclaim_expired(125).expect("reclaim expired");
        assert_eq!(reclaimed, vec!["blake3:job-01".to_string()]);

        // Stale worker-a cannot reclaim with equal/lower fence1.
        assert_eq!(
            reg.claim_job("blake3:job-01", "worker-a", "sess-a", fence1, 25, 126),
            Err(JobFenceError::StaleFenceToken {
                job_ref: "blake3:job-01".into(),
                high_water: fence1,
                presented: fence1,
            })
        );

        // Worker-b claims with strictly higher fence2 and starts execution.
        let c2 = reg.claim_job("blake3:job-01", "worker-b", "sess-b", fence2, 30, 126).expect("worker-b takes over");
        assert_eq!(c2.attempt, 2);
        reg.start_job("blake3:job-01", "worker-b", fence2, 127).expect("worker-b starts");

        // Stale worker-a wakes up and tries to complete or fail the job with fence1 -> REJECTED!
        assert_eq!(
            reg.complete_job("blake3:job-01", "worker-a", fence1, "blake3:stale-receipt", 130),
            Err(JobFenceError::StaleFenceToken {
                job_ref: "blake3:job-01".into(),
                high_water: fence2,
                presented: fence1,
            })
        );
        assert_eq!(
            reg.fail_job("blake3:job-01", "worker-a", fence1, "stale failure", 130),
            Err(JobFenceError::StaleFenceToken {
                job_ref: "blake3:job-01".into(),
                high_water: fence2,
                presented: fence1,
            })
        );

        // Active worker-b completes cleanly with fence2.
        let done = reg
            .complete_job("blake3:job-01", "worker-b", fence2, "blake3:valid-receipt", 135)
            .expect("worker-b completes");
        assert_eq!(done.phase, JobOwnershipPhase::Completed);
        assert_eq!(done.last_receipt_ref.as_deref(), Some("blake3:valid-receipt"));
        let _packed = done.to_packed_value();

        // Further mutation after terminal Completed is rejected even with higher fence.
        let fence3 = JobFenceToken {
            term: 3,
            log_index: 20,
            sequence: 3,
        };
        assert_eq!(
            reg.claim_job("blake3:job-01", "worker-c", "sess-c", fence3, 30, 140),
            Err(JobFenceError::JobTerminal {
                job_ref: "blake3:job-01".into(),
                phase: JobOwnershipPhase::Completed,
            })
        );

        // Rejected calls with now_tick = u64::MAX must NOT poison logical_tick.
        assert!(matches!(
            reg.complete_job("blake3:job-01", "worker-a", fence1, "blake3:stale", u64::MAX),
            Err(JobFenceError::JobTerminal { .. })
        ));
        assert!(matches!(
            reg.claim_job("blake3:job-01", "worker-c", "sess-c", fence3, 30, u64::MAX),
            Err(JobFenceError::EmptyField("lease_ticks"))
        ));
        assert_eq!(reg.logical_tick(), 135);
    }
}
