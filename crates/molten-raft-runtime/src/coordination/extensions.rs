//! Distributed barriers, service registries, and fenced Job DAG ownership transitions for
//! [`super::ReplicatedCoordinationMachine`].
// r[impl molten.coordination.replicated_raft_backend]

pub(super) struct BarrierArrival {
    pub(super) barrier_id: String,
    pub(super) participant_id: String,
    pub(super) required_participants: u64,
}

pub(super) struct DeregisterServiceInput<'a> {
    pub(super) service_id: &'a str,
    pub(super) instance_id: &'a str,
    pub(super) fence: super::types::WireFenceToken,
}

pub(super) struct ReleaseJobInput<'a> {
    pub(super) job_id: &'a str,
    pub(super) owner_id: &'a str,
    pub(super) fence: super::types::WireFenceToken,
}

pub(super) struct ServiceRegistrationInput {
    pub(super) service_id: String,
    pub(super) instance_id: String,
    pub(super) endpoint_ref: String,
    pub(super) metadata: std::collections::BTreeMap<String, String>,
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
    pub(super) fence: super::types::WireFenceToken,
    pub(super) stage_ref: String,
}

impl super::engine::ReplicatedCoordinationMachine {
    pub(super) fn apply_barrier(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        arrival: BarrierArrival,
    ) -> super::outcomes::AppliedCoordinationResult {
        let BarrierArrival {
            barrier_id,
            participant_id,
            required_participants,
        } = arrival;
        self.advance_applied_markers(position);
        if required_participants == 0 || barrier_id.is_empty() || participant_id.is_empty() {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::Rejected(
                "barrier requires non-empty ids and positive required_participants".to_owned(),
            ));
        }
        let entry = self.barriers.entry(barrier_id.clone()).or_insert_with(|| super::types::BarrierStateEntry {
            barrier_id: barrier_id.clone(),
            required_participants,
            arrived: std::collections::BTreeSet::new(),
            released: false,
        });
        entry.arrived.insert(participant_id);
        let Ok(arrived_count) = u64::try_from(entry.arrived.len()) else {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::Rejected(
                "barrier arrived participant count exceeds u64::MAX".to_owned(),
            ));
        };
        if arrived_count >= entry.required_participants {
            entry.released = true;
        }
        debug_assert!(arrived_count >= 1);
        debug_assert!(entry.required_participants >= 1);
        super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::BarrierUpdated {
            barrier_id,
            arrived_count,
            required_participants: entry.required_participants,
            released: entry.released,
        })
    }

    pub(super) fn apply_register_service(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        input: ServiceRegistrationInput,
    ) -> super::outcomes::AppliedCoordinationResult {
        self.advance_applied_markers(position);
        if input.service_id.is_empty() || input.instance_id.is_empty() || input.lease_ticks == 0 {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::Rejected(
                "service registration requires non-empty ids and positive lease_ticks".to_owned(),
            ));
        }
        let key = format!("svc:{}:{}", input.service_id, input.instance_id);
        let fence = self.mint_extra_fence(&key, position);
        let entry = super::types::ServiceRegistrationEntry {
            service_id: input.service_id,
            instance_id: input.instance_id,
            endpoint_ref: input.endpoint_ref,
            metadata: input.metadata,
            fence,
            lease_expires_tick: input.now_tick.saturating_add(input.lease_ticks),
        };
        self.services.insert(key, entry.clone());
        debug_assert!(entry.lease_expires_tick >= input.now_tick);
        debug_assert!(!entry.service_id.is_empty());
        super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::ServiceRegistered(
            entry,
        ))
    }

    pub(super) fn apply_deregister_service(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        request: DeregisterServiceInput<'_>,
    ) -> super::outcomes::AppliedCoordinationResult {
        let DeregisterServiceInput {
            service_id,
            instance_id,
            fence,
        } = request;
        self.advance_applied_markers(position);
        let key = format!("svc:{service_id}:{instance_id}");
        if let Err(denial) = self.check_extra_fence(&key, fence) {
            return super::outcomes::AppliedCoordinationResult::Denied(denial);
        }
        let Some(existing) = self.services.get(&key) else {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::NotFound {
                resource: key,
            });
        };
        if existing.fence != fence {
            return super::outcomes::AppliedCoordinationResult::Denied(
                super::outcomes::CoordinationDenial::StaleFenceToken {
                    resource: key,
                    presented: fence,
                    highest_known: existing.fence,
                },
            );
        }
        self.services.remove(&key);
        debug_assert!(!self.services.contains_key(&key));
        debug_assert!(self.last_applied_index() >= position.index);
        super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::ServiceDeregistered {
            service_id: service_id.to_owned(),
            instance_id: instance_id.to_owned(),
            fence,
        })
    }

    pub(super) fn apply_claim_job(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        input: JobClaimInput,
    ) -> super::outcomes::AppliedCoordinationResult {
        self.advance_applied_markers(position);
        if input.job_id.is_empty() || input.owner_id.is_empty() || input.lease_ticks == 0 {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::Rejected(
                "job claim requires non-empty ids and positive lease_ticks".to_owned(),
            ));
        }
        let resource = format!("job:{}", input.job_id);
        if let Some(existing) = self.jobs.get(&input.job_id)
            && existing.lease_expires_tick > input.now_tick
            && existing.owner_id != input.owner_id
        {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::LockHeld {
                key: resource,
                holder: existing.owner_id.clone(),
                expires_tick: existing.lease_expires_tick,
            });
        }
        let fence = self.mint_extra_fence(&resource, position);
        let entry = super::types::JobOwnershipEntry {
            job_id: input.job_id.clone(),
            owner_id: input.owner_id,
            dag_epoch: input.dag_epoch,
            stage_ref: None,
            fence,
            lease_expires_tick: input.now_tick.saturating_add(input.lease_ticks),
        };
        self.jobs.insert(input.job_id, entry.clone());
        debug_assert!(entry.lease_expires_tick >= input.now_tick);
        debug_assert!(!entry.owner_id.is_empty());
        super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::JobOwnershipClaimed(
            entry,
        ))
    }

    pub(super) fn apply_advance_job_stage(
        &mut self,
        input: AdvanceJobStageInput<'_>,
    ) -> super::outcomes::AppliedCoordinationResult {
        let AdvanceJobStageInput {
            log_index,
            term,
            job_id,
            owner_id,
            fence,
            stage_ref,
        } = input;
        self.advance_applied_markers(molten_raft_core::model::LogPosition { index: log_index, term });
        let resource = format!("job:{job_id}");
        if let Err(denial) = self.check_extra_fence(&resource, fence) {
            return super::outcomes::AppliedCoordinationResult::Denied(denial);
        }
        let Some(existing) = self.jobs.get_mut(job_id) else {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::NotFound {
                resource,
            });
        };
        if existing.owner_id != owner_id {
            return super::outcomes::AppliedCoordinationResult::Denied(
                super::outcomes::CoordinationDenial::OwnerMismatch {
                    resource,
                    expected: existing.owner_id.clone(),
                    presented: owner_id.to_owned(),
                },
            );
        }
        if existing.fence != fence {
            return super::outcomes::AppliedCoordinationResult::Denied(
                super::outcomes::CoordinationDenial::StaleFenceToken {
                    resource,
                    presented: fence,
                    highest_known: existing.fence,
                },
            );
        }
        existing.stage_ref = Some(stage_ref);
        debug_assert_eq!(existing.owner_id, owner_id);
        debug_assert_eq!(existing.fence, fence);
        super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::JobStageAdvanced(
            existing.clone(),
        ))
    }

    pub(super) fn apply_release_job(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        request: ReleaseJobInput<'_>,
    ) -> super::outcomes::AppliedCoordinationResult {
        let ReleaseJobInput {
            job_id,
            owner_id,
            fence,
        } = request;
        self.advance_applied_markers(position);
        let resource = format!("job:{job_id}");
        if let Err(denial) = self.check_extra_fence(&resource, fence) {
            return super::outcomes::AppliedCoordinationResult::Denied(denial);
        }
        let Some(existing) = self.jobs.get(job_id) else {
            return super::outcomes::AppliedCoordinationResult::Denied(super::outcomes::CoordinationDenial::NotFound {
                resource,
            });
        };
        if existing.owner_id != owner_id {
            return super::outcomes::AppliedCoordinationResult::Denied(
                super::outcomes::CoordinationDenial::OwnerMismatch {
                    resource,
                    expected: existing.owner_id.clone(),
                    presented: owner_id.to_owned(),
                },
            );
        }
        if existing.fence != fence {
            return super::outcomes::AppliedCoordinationResult::Denied(
                super::outcomes::CoordinationDenial::StaleFenceToken {
                    resource,
                    presented: fence,
                    highest_known: existing.fence,
                },
            );
        }
        self.jobs.remove(job_id);
        debug_assert!(!self.jobs.contains_key(job_id));
        debug_assert!(self.last_applied_index() >= position.index);
        super::outcomes::AppliedCoordinationResult::Applied(
            super::outcomes::CoordinationOutcome::JobOwnershipReleased {
                job_id: job_id.to_owned(),
                owner_id: owner_id.to_owned(),
                fence,
            },
        )
    }
}
