//! Distributed barriers, service registries, and fenced Job DAG ownership transitions for
//! [`super::ReplicatedCoordinationMachine`].
// r[impl molten.coordination.replicated_raft_backend]

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use super::machine::ReplicatedCoordinationMachine;
use super::outcomes::AppliedCoordinationResult;
use super::outcomes::CoordinationDenial;
use super::outcomes::CoordinationOutcome;
use super::types::BarrierStateEntry;
use super::types::JobOwnershipEntry;
use super::types::ServiceRegistrationEntry;
use super::types::WireFenceToken;

pub(super) struct ServiceRegistrationInput {
    pub(super) service_id: String,
    pub(super) instance_id: String,
    pub(super) endpoint_ref: String,
    pub(super) metadata: BTreeMap<String, String>,
    pub(super) lease_ticks: u64,
    pub(super) now_tick: u64,
}

pub(super) struct JobClaimInput {
    pub(super) job_id: String,
    pub(super) owner_id: String,
    pub(super) dag_epoch: u64,
    pub(super) lease_ticks: u64,
    pub(super) now_tick: u64,
}

pub(super) struct AdvanceJobStageInput<'a> {
    pub(super) log_index: u64,
    pub(super) term: u64,
    pub(super) job_id: &'a str,
    pub(super) owner_id: &'a str,
    pub(super) fence: WireFenceToken,
    pub(super) stage_ref: String,
}

impl ReplicatedCoordinationMachine {
    pub(super) fn apply_barrier(
        &mut self,
        log_index: u64,
        term: u64,
        barrier_id: String,
        participant_id: String,
        required_participants: u64,
    ) -> AppliedCoordinationResult {
        self.advance_applied_markers(log_index, term);
        if required_participants == 0 || barrier_id.is_empty() || participant_id.is_empty() {
            return AppliedCoordinationResult::Denied(CoordinationDenial::Rejected(
                "barrier requires non-empty ids and positive required_participants".to_owned(),
            ));
        }
        let entry = self.barriers.entry(barrier_id.clone()).or_insert_with(|| BarrierStateEntry {
            barrier_id: barrier_id.clone(),
            required_participants,
            arrived: BTreeSet::new(),
            released: false,
        });
        entry.arrived.insert(participant_id);
        let Ok(arrived_count) = u64::try_from(entry.arrived.len()) else {
            return AppliedCoordinationResult::Denied(CoordinationDenial::Rejected(
                "barrier arrived participant count exceeds u64::MAX".to_owned(),
            ));
        };
        if arrived_count >= entry.required_participants {
            entry.released = true;
        }
        AppliedCoordinationResult::Applied(CoordinationOutcome::BarrierUpdated {
            barrier_id,
            arrived_count,
            required_participants: entry.required_participants,
            released: entry.released,
        })
    }

    pub(super) fn apply_register_service(
        &mut self,
        log_index: u64,
        term: u64,
        input: ServiceRegistrationInput,
    ) -> AppliedCoordinationResult {
        self.advance_applied_markers(log_index, term);
        if input.service_id.is_empty() || input.instance_id.is_empty() || input.lease_ticks == 0 {
            return AppliedCoordinationResult::Denied(CoordinationDenial::Rejected(
                "service registration requires non-empty ids and positive lease_ticks".to_owned(),
            ));
        }
        let key = format!("svc:{}:{}", input.service_id, input.instance_id);
        let fence = self.mint_extra_fence(&key, term, log_index);
        let entry = ServiceRegistrationEntry {
            service_id: input.service_id,
            instance_id: input.instance_id,
            endpoint_ref: input.endpoint_ref,
            metadata: input.metadata,
            fence,
            lease_expires_tick: input.now_tick.saturating_add(input.lease_ticks),
        };
        self.services.insert(key, entry.clone());
        AppliedCoordinationResult::Applied(CoordinationOutcome::ServiceRegistered(entry))
    }

    pub(super) fn apply_deregister_service(
        &mut self,
        log_index: u64,
        term: u64,
        service_id: &str,
        instance_id: &str,
        fence: WireFenceToken,
    ) -> AppliedCoordinationResult {
        self.advance_applied_markers(log_index, term);
        let key = format!("svc:{service_id}:{instance_id}");
        if let Err(denial) = self.check_extra_fence(&key, fence) {
            return AppliedCoordinationResult::Denied(denial);
        }
        let Some(existing) = self.services.get(&key) else {
            return AppliedCoordinationResult::Denied(CoordinationDenial::NotFound { resource: key });
        };
        if existing.fence != fence {
            return AppliedCoordinationResult::Denied(CoordinationDenial::StaleFenceToken {
                resource: key,
                presented: fence,
                highest_known: existing.fence,
            });
        }
        self.services.remove(&key);
        AppliedCoordinationResult::Applied(CoordinationOutcome::ServiceDeregistered {
            service_id: service_id.to_owned(),
            instance_id: instance_id.to_owned(),
            fence,
        })
    }

    pub(super) fn apply_claim_job(
        &mut self,
        log_index: u64,
        term: u64,
        input: JobClaimInput,
    ) -> AppliedCoordinationResult {
        self.advance_applied_markers(log_index, term);
        if input.job_id.is_empty() || input.owner_id.is_empty() || input.lease_ticks == 0 {
            return AppliedCoordinationResult::Denied(CoordinationDenial::Rejected(
                "job claim requires non-empty ids and positive lease_ticks".to_owned(),
            ));
        }
        let resource = format!("job:{}", input.job_id);
        if let Some(existing) = self.jobs.get(&input.job_id)
            && existing.lease_expires_tick > input.now_tick
            && existing.owner_id != input.owner_id
        {
            return AppliedCoordinationResult::Denied(CoordinationDenial::LockHeld {
                key: resource,
                holder: existing.owner_id.clone(),
                expires_tick: existing.lease_expires_tick,
            });
        }
        let fence = self.mint_extra_fence(&resource, term, log_index);
        let entry = JobOwnershipEntry {
            job_id: input.job_id.clone(),
            owner_id: input.owner_id,
            dag_epoch: input.dag_epoch,
            stage_ref: None,
            fence,
            lease_expires_tick: input.now_tick.saturating_add(input.lease_ticks),
        };
        self.jobs.insert(input.job_id, entry.clone());
        AppliedCoordinationResult::Applied(CoordinationOutcome::JobOwnershipClaimed(entry))
    }

    pub(super) fn apply_advance_job_stage(&mut self, input: AdvanceJobStageInput<'_>) -> AppliedCoordinationResult {
        let AdvanceJobStageInput {
            log_index,
            term,
            job_id,
            owner_id,
            fence,
            stage_ref,
        } = input;
        self.advance_applied_markers(log_index, term);
        let resource = format!("job:{job_id}");
        if let Err(denial) = self.check_extra_fence(&resource, fence) {
            return AppliedCoordinationResult::Denied(denial);
        }
        let Some(existing) = self.jobs.get_mut(job_id) else {
            return AppliedCoordinationResult::Denied(CoordinationDenial::NotFound { resource });
        };
        if existing.owner_id != owner_id {
            return AppliedCoordinationResult::Denied(CoordinationDenial::OwnerMismatch {
                resource,
                expected: existing.owner_id.clone(),
                presented: owner_id.to_owned(),
            });
        }
        if existing.fence != fence {
            return AppliedCoordinationResult::Denied(CoordinationDenial::StaleFenceToken {
                resource,
                presented: fence,
                highest_known: existing.fence,
            });
        }
        existing.stage_ref = Some(stage_ref);
        AppliedCoordinationResult::Applied(CoordinationOutcome::JobStageAdvanced(existing.clone()))
    }

    pub(super) fn apply_release_job(
        &mut self,
        log_index: u64,
        term: u64,
        job_id: &str,
        owner_id: &str,
        fence: WireFenceToken,
    ) -> AppliedCoordinationResult {
        self.advance_applied_markers(log_index, term);
        let resource = format!("job:{job_id}");
        if let Err(denial) = self.check_extra_fence(&resource, fence) {
            return AppliedCoordinationResult::Denied(denial);
        }
        let Some(existing) = self.jobs.get(job_id) else {
            return AppliedCoordinationResult::Denied(CoordinationDenial::NotFound { resource });
        };
        if existing.owner_id != owner_id {
            return AppliedCoordinationResult::Denied(CoordinationDenial::OwnerMismatch {
                resource,
                expected: existing.owner_id.clone(),
                presented: owner_id.to_owned(),
            });
        }
        if existing.fence != fence {
            return AppliedCoordinationResult::Denied(CoordinationDenial::StaleFenceToken {
                resource,
                presented: fence,
                highest_known: existing.fence,
            });
        }
        self.jobs.remove(job_id);
        AppliedCoordinationResult::Applied(CoordinationOutcome::JobOwnershipReleased {
            job_id: job_id.to_owned(),
            owner_id: owner_id.to_owned(),
            fence,
        })
    }
}
