use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn apply_scheduler(
    state: &DistributedSchedulerState,
    operation: &DistributedSchedulerOperation,
) -> Result<ReferenceServiceTransition, ReferenceServiceIssue> {
    let mut next = state.clone();
    let decision = match operation {
        DistributedSchedulerOperation::Submit { job_id } => {
            validate_identifier("job-id", job_id)?;
            if next.jobs.contains_key(job_id) {
                return Err(ReferenceServiceIssue::DuplicateJob(job_id.clone()));
            }
            next.jobs.insert(job_id.clone(), ReferenceJobState {
                phase: ReferenceJobPhase::Pending,
                lease_owner: None,
                lease_epoch: INITIAL_LEASE_EPOCH,
                authoritative_completion_ref: None,
            });
            ReferenceTransitionDecision::Applied
        }
        DistributedSchedulerOperation::Lease { job_id, owner } => {
            validate_identifier("job-id", job_id)?;
            validate_identifier("lease-owner", owner)?;
            let job = next.jobs.get_mut(job_id).ok_or_else(|| ReferenceServiceIssue::UnknownJob(job_id.clone()))?;
            require_phase(job_id, job.phase, ReferenceJobPhase::Pending)?;
            job.lease_epoch = job
                .lease_epoch
                .checked_add(LEASE_EPOCH_INCREMENT)
                .ok_or(ReferenceServiceIssue::LeaseEpochOverflow)?;
            job.phase = ReferenceJobPhase::Leased;
            job.lease_owner = Some(owner.clone());
            ReferenceTransitionDecision::Applied
        }
        DistributedSchedulerOperation::Complete {
            job_id,
            owner,
            completion_ref,
            assignment_token,
        } => {
            validate_identifier("job-id", job_id)?;
            validate_identifier("completion-owner", owner)?;
            validate_reference("completion-ref", completion_ref)?;
            validate_reference("assignment-token", assignment_token)?;
            let job = next.jobs.get_mut(job_id).ok_or_else(|| ReferenceServiceIssue::UnknownJob(job_id.clone()))?;
            complete_job(job, job_id, owner, completion_ref, assignment_token)?;
            ReferenceTransitionDecision::Applied
        }
        DistributedSchedulerOperation::Failover { job_id, next_owner } => {
            validate_identifier("job-id", job_id)?;
            validate_identifier("failover-owner", next_owner)?;
            let job = next.jobs.get_mut(job_id).ok_or_else(|| ReferenceServiceIssue::UnknownJob(job_id.clone()))?;
            require_phase(job_id, job.phase, ReferenceJobPhase::Leased)?;
            job.lease_epoch = job
                .lease_epoch
                .checked_add(LEASE_EPOCH_INCREMENT)
                .ok_or(ReferenceServiceIssue::LeaseEpochOverflow)?;
            job.lease_owner = Some(next_owner.clone());
            ReferenceTransitionDecision::Applied
        }
    };
    let next_state = ReferenceServiceState::DistributedScheduler(next);
    Ok(reference_transition(next_state, decision, super::REQUIRED_SIMULATION_PORT_CLASSES.to_vec(), vec![
        "single-authoritative-completion",
        "completion-requires-current-lease",
    ]))
}

fn complete_job(
    job: &mut ReferenceJobState,
    job_id: &str,
    owner: &str,
    completion_ref: &str,
    assignment_token: &str,
) -> Result<(), ReferenceServiceIssue> {
    if job.authoritative_completion_ref.is_some() {
        return Err(ReferenceServiceIssue::DuplicateAuthoritativeCompletion(job_id.to_string()));
    }
    require_phase(job_id, job.phase, ReferenceJobPhase::Leased)?;
    let expected = job
        .lease_owner
        .as_deref()
        .ok_or_else(|| ReferenceServiceIssue::MissingLeaseOwner(job_id.to_string()))?;
    if expected != owner {
        return Err(ReferenceServiceIssue::LeaseOwnerMismatch {
            job_id: job_id.to_string(),
            expected: expected.to_string(),
            actual: owner.to_string(),
        });
    }
    // A matching owner is not enough: an earlier assignment of the same
    // job to this owner must not authorize a later completion.
    if scheduler_assignment_token(job_id, owner, job.lease_epoch) != assignment_token {
        return Err(ReferenceServiceIssue::StaleAssignmentToken {
            job_id: job_id.to_string(),
            expected_epoch: job.lease_epoch,
        });
    }
    job.phase = ReferenceJobPhase::Completed;
    job.authoritative_completion_ref = Some(completion_ref.to_string());
    Ok(())
}

fn require_phase(
    job_id: &str,
    actual: ReferenceJobPhase,
    expected: ReferenceJobPhase,
) -> Result<(), ReferenceServiceIssue> {
    if actual == expected {
        Ok(())
    } else {
        Err(ReferenceServiceIssue::InvalidJobPhase {
            job_id: job_id.to_string(),
            expected,
            actual,
        })
    }
}

const SCHEDULER_ASSIGNMENT_DOMAIN: &[u8] = b"molten.fabric-simulation.scheduler-assignment.v1";

// r[impl molten.fabric_simulation.assignment_token]
pub fn scheduler_assignment_token(job_id: &str, owner: &str, lease_epoch: u64) -> String {
    let capacity_bytes = SCHEDULER_ASSIGNMENT_DOMAIN
        .len()
        .saturating_add(super::MAX_WORLD_IDENTIFIER_BYTES.saturating_mul(2))
        .saturating_add(size_of::<u64>())
        .saturating_add(3);
    let mut material = Vec::with_capacity(capacity_bytes);
    material.extend_from_slice(SCHEDULER_ASSIGNMENT_DOMAIN);
    material.push(0);
    material.extend_from_slice(job_id.as_bytes());
    material.push(0);
    material.extend_from_slice(owner.as_bytes());
    material.push(0);
    material.extend_from_slice(&lease_epoch.to_le_bytes());
    format!("blake3:{}", blake3::hash(&material).to_hex())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulerCompletionCheck {
    pub completions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulerCompletionCheckIssue {
    MalformedHistory {
        position: usize,
    },
    CompletionWithoutAssignment {
        position: usize,
        job_id: String,
    },
    StaleAssignment {
        position: usize,
        job_id: String,
        assignment_epoch: u64,
    },
    DuplicateCompletion {
        position: usize,
        job_id: String,
    },
}

struct RecordedAssignment {
    owner: String,
    lease_epoch: u64,
    completed: bool,
}

/// Independent history check: it derives assignment facts from recorded scheduler
/// operations and never consults a transition's reported invariant names.
// r[impl molten.fabric_simulation.stale_completion_check]
pub fn check_scheduler_completion_history(
    operations: &[DistributedSchedulerOperation],
) -> Result<SchedulerCompletionCheck, SchedulerCompletionCheckIssue> {
    let mut jobs: alloc::collections::BTreeMap<&str, Option<RecordedAssignment>> = alloc::collections::BTreeMap::new();
    let mut completions = 0_usize;
    for (position, operation) in operations.iter().enumerate() {
        match operation {
            DistributedSchedulerOperation::Submit { job_id } => {
                if jobs.insert(job_id.as_str(), None).is_some() {
                    return Err(SchedulerCompletionCheckIssue::MalformedHistory { position });
                }
            }
            DistributedSchedulerOperation::Lease { job_id, owner } => {
                let slot = jobs
                    .get_mut(job_id.as_str())
                    .ok_or(SchedulerCompletionCheckIssue::MalformedHistory { position })?;
                if slot.is_some() {
                    return Err(SchedulerCompletionCheckIssue::MalformedHistory { position });
                }
                let lease_epoch = INITIAL_LEASE_EPOCH
                    .checked_add(LEASE_EPOCH_INCREMENT)
                    .ok_or(SchedulerCompletionCheckIssue::MalformedHistory { position })?;
                *slot = Some(RecordedAssignment {
                    owner: owner.clone(),
                    lease_epoch,
                    completed: false,
                });
            }
            DistributedSchedulerOperation::Failover { job_id, next_owner } => {
                let slot = jobs
                    .get_mut(job_id.as_str())
                    .ok_or(SchedulerCompletionCheckIssue::MalformedHistory { position })?;
                let assignment = slot.as_mut().ok_or(SchedulerCompletionCheckIssue::MalformedHistory { position })?;
                assignment.lease_epoch = assignment
                    .lease_epoch
                    .checked_add(LEASE_EPOCH_INCREMENT)
                    .ok_or(SchedulerCompletionCheckIssue::MalformedHistory { position })?;
                assignment.owner = next_owner.clone();
                assignment.completed = false;
            }
            DistributedSchedulerOperation::Complete {
                job_id,
                owner,
                assignment_token,
                ..
            } => {
                let slot = jobs
                    .get_mut(job_id.as_str())
                    .ok_or(SchedulerCompletionCheckIssue::MalformedHistory { position })?;
                record_completion(slot, position, job_id, owner, assignment_token)?;
                completions = completions.saturating_add(1);
            }
        }
    }
    Ok(SchedulerCompletionCheck { completions })
}

fn record_completion(
    slot: &mut Option<RecordedAssignment>,
    position: usize,
    job_id: &str,
    owner: &str,
    assignment_token: &str,
) -> Result<(), SchedulerCompletionCheckIssue> {
    let assignment = slot.as_mut().ok_or_else(|| SchedulerCompletionCheckIssue::CompletionWithoutAssignment {
        position,
        job_id: job_id.to_string(),
    })?;
    if assignment.completed {
        return Err(SchedulerCompletionCheckIssue::DuplicateCompletion {
            position,
            job_id: job_id.to_string(),
        });
    }
    let is_current_assignment = assignment.owner == owner
        && scheduler_assignment_token(job_id, owner, assignment.lease_epoch) == assignment_token;
    if !is_current_assignment {
        return Err(SchedulerCompletionCheckIssue::StaleAssignment {
            position,
            job_id: job_id.to_string(),
            assignment_epoch: assignment.lease_epoch,
        });
    }
    assignment.completed = true;
    Ok(())
}
