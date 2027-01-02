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
            validate_identifier(crate::shared::FieldTag("job-id"), job_id)?;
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
            validate_identifier(crate::shared::FieldTag("job-id"), job_id)?;
            validate_identifier(crate::shared::FieldTag("lease-owner"), owner)?;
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
            validate_identifier(crate::shared::FieldTag("job-id"), job_id)?;
            validate_identifier(crate::shared::FieldTag("completion-owner"), owner)?;
            validate_reference(crate::shared::FieldTag("completion-ref"), completion_ref)?;
            validate_reference(crate::shared::FieldTag("assignment-token"), assignment_token)?;
            let job = next.jobs.get_mut(job_id).ok_or_else(|| ReferenceServiceIssue::UnknownJob(job_id.clone()))?;
            complete_job(job, JobCompletionInput {
                job_id,
                owner,
                completion_ref,
                assignment_token,
            })?;
            ReferenceTransitionDecision::Applied
        }
        DistributedSchedulerOperation::Failover { job_id, next_owner } => {
            validate_identifier(crate::shared::FieldTag("job-id"), job_id)?;
            validate_identifier(crate::shared::FieldTag("failover-owner"), next_owner)?;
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

struct JobCompletionInput<'a> {
    job_id: &'a str,
    owner: &'a str,
    completion_ref: &'a str,
    assignment_token: &'a str,
}

fn complete_job(job: &mut ReferenceJobState, input: JobCompletionInput<'_>) -> Result<(), ReferenceServiceIssue> {
    if job.authoritative_completion_ref.is_some() {
        return Err(ReferenceServiceIssue::DuplicateAuthoritativeCompletion(input.job_id.to_string()));
    }
    require_phase(input.job_id, job.phase, ReferenceJobPhase::Leased)?;
    let expected = job
        .lease_owner
        .as_deref()
        .ok_or_else(|| ReferenceServiceIssue::MissingLeaseOwner(input.job_id.to_string()))?;
    if expected != input.owner {
        return Err(ReferenceServiceIssue::LeaseOwnerMismatch {
            job_id: input.job_id.to_string(),
            expected: expected.to_string(),
            actual: input.owner.to_string(),
        });
    }
    // A matching owner is not enough: an earlier assignment of the same
    // job to this owner must not authorize a later completion.
    let expected_token = scheduler_assignment_token(AssignmentTokenInput {
        job_id: input.job_id,
        owner: input.owner,
        lease_epoch: job.lease_epoch,
    });
    if expected_token != input.assignment_token {
        return Err(ReferenceServiceIssue::StaleAssignmentToken {
            job_id: input.job_id.to_string(),
            expected_epoch: job.lease_epoch,
        });
    }
    job.phase = ReferenceJobPhase::Completed;
    job.authoritative_completion_ref = Some(input.completion_ref.to_string());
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

/// Inputs bound into a scheduler assignment token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignmentTokenInput<'a> {
    pub job_id: &'a str,
    pub owner: &'a str,
    pub lease_epoch: u64,
}

// r[impl molten.fabric_simulation.assignment_token]
pub fn scheduler_assignment_token(input: AssignmentTokenInput<'_>) -> String {
    let capacity_bytes = SCHEDULER_ASSIGNMENT_DOMAIN
        .len()
        .saturating_add(super::MAX_WORLD_IDENTIFIER_BYTES.saturating_mul(2))
        .saturating_add(size_of::<u64>())
        .saturating_add(3);
    let mut material = Vec::with_capacity(capacity_bytes);
    material.extend_from_slice(SCHEDULER_ASSIGNMENT_DOMAIN);
    material.push(0);
    material.extend_from_slice(input.job_id.as_bytes());
    material.push(0);
    material.extend_from_slice(input.owner.as_bytes());
    material.push(0);
    material.extend_from_slice(&input.lease_epoch.to_le_bytes());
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
                record_completion(slot, RecordedCompletionInput {
                    position,
                    job_id,
                    owner,
                    assignment_token,
                })?;
                completions = completions.saturating_add(1);
            }
        }
    }
    Ok(SchedulerCompletionCheck { completions })
}

struct RecordedCompletionInput<'a> {
    position: usize,
    job_id: &'a str,
    owner: &'a str,
    assignment_token: &'a str,
}

fn record_completion(
    slot: &mut Option<RecordedAssignment>,
    input: RecordedCompletionInput<'_>,
) -> Result<(), SchedulerCompletionCheckIssue> {
    let assignment = slot.as_mut().ok_or_else(|| SchedulerCompletionCheckIssue::CompletionWithoutAssignment {
        position: input.position,
        job_id: input.job_id.to_string(),
    })?;
    if assignment.completed {
        return Err(SchedulerCompletionCheckIssue::DuplicateCompletion {
            position: input.position,
            job_id: input.job_id.to_string(),
        });
    }
    let expected = scheduler_assignment_token(AssignmentTokenInput {
        job_id: input.job_id,
        owner: input.owner,
        lease_epoch: assignment.lease_epoch,
    });
    if assignment.owner != input.owner || expected != input.assignment_token {
        return Err(SchedulerCompletionCheckIssue::StaleAssignment {
            position: input.position,
            job_id: input.job_id.to_string(),
            assignment_epoch: assignment.lease_epoch,
        });
    }
    assignment.completed = true;
    Ok(())
}
