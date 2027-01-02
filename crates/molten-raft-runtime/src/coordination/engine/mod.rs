//! Deterministic Raft state machine combining `molten-coordination-core::replicated` with
//! distributed barriers, service registries, and fenced Job DAG ownership.
// r[impl molten.coordination.replicated_raft_backend]

mod adapter;

pub use adapter::ReplicatedCoordinationStateMachine;

/// Pure deterministic coordination state machine composed over
/// [`molten_coordination_core::replicated::ReplicatedControlState`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplicatedCoordinationMachine {
    pub(super) core: molten_coordination_core::replicated::ReplicatedControlState,
    pub(super) barriers: std::collections::BTreeMap<String, super::types::BarrierStateEntry>,
    pub(super) services: std::collections::BTreeMap<String, super::types::ServiceRegistrationEntry>,
    pub(super) jobs: std::collections::BTreeMap<String, super::types::JobOwnershipEntry>,
    pub(super) extra_fences: std::collections::BTreeMap<String, super::types::WireFenceToken>,
    pub(super) extra_sequence: u64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedCoordinationSnapshot {
    core_preserves_bytes: Vec<u8>,
    barriers: std::collections::BTreeMap<String, super::types::BarrierStateEntry>,
    services: std::collections::BTreeMap<String, super::types::ServiceRegistrationEntry>,
    jobs: std::collections::BTreeMap<String, super::types::JobOwnershipEntry>,
    extra_fences: std::collections::BTreeMap<String, super::types::WireFenceToken>,
    extra_sequence: u64,
}

impl ReplicatedCoordinationMachine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            core: molten_coordination_core::replicated::ReplicatedControlState::new(),
            extra_sequence: 1,
            ..Self::default()
        }
    }

    #[must_use]
    pub const fn last_applied_index(&self) -> u64 {
        self.core.last_applied_index
    }

    #[must_use]
    pub const fn last_applied_term(&self) -> u64 {
        self.core.last_applied_term
    }

    #[must_use]
    pub fn snapshot_view(&self) -> super::outcomes::CoordinationSnapshotView {
        let locks = self.core.locks.iter().map(|(k, v)| {
            (k.clone(), (v.owner.clone(), super::types::WireFenceToken::from(v.fence), v.lease_expires_tick))
        });
        let elections = self.core.elections.iter().map(|(k, v)| {
            (k.clone(), (v.leader.clone(), super::types::WireFenceToken::from(v.fence), v.lease_expires_tick))
        });
        super::outcomes::CoordinationSnapshotView {
            last_applied_index: self.core.last_applied_index,
            last_applied_term: self.core.last_applied_term,
            logical_tick: self.core.logical_tick,
            locks: locks.collect(),
            counters: self.core.counters.clone(),
            elections: elections.collect(),
            services: self.services.clone(),
            barriers: self.barriers.clone(),
            jobs: self.jobs.clone(),
        }
    }

    /// Deterministically apply one committed Raft log entry `(position, command)`.
    pub fn apply_committed(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        cmd: super::types::CoordinationCommand,
    ) -> super::outcomes::AppliedCoordinationResult {
        match cmd {
            super::types::CoordinationCommand::ExpireTick { now_tick } => self.apply_expire_tick(position, now_tick),
            super::types::CoordinationCommand::ArriveBarrier {
                barrier_id,
                participant_id,
                required_participants,
            } => self.apply_barrier(position, super::extensions::BarrierArrival {
                barrier_id,
                participant_id,
                required_participants,
            }),
            super::types::CoordinationCommand::RegisterService {
                service_id,
                instance_id,
                endpoint_ref,
                metadata,
                lease_ticks,
                now_tick,
            } => self.apply_register_service(position, super::extensions::ServiceRegistrationInput {
                service_id,
                instance_id,
                endpoint_ref,
                metadata,
                lease_ticks,
                now_tick,
            }),
            super::types::CoordinationCommand::DeregisterService {
                service_id,
                instance_id,
                fence,
            } => self.apply_deregister_service(position, super::extensions::DeregisterServiceInput {
                service_id: &service_id,
                instance_id: &instance_id,
                fence,
            }),
            super::types::CoordinationCommand::ClaimJobOwnership { .. }
            | super::types::CoordinationCommand::AdvanceJobStage { .. }
            | super::types::CoordinationCommand::ReleaseJobOwnership { .. } => self.apply_job_command(position, cmd),
            core_cmd => self.apply_core_command(position, core_cmd),
        }
    }

    fn apply_job_command(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        cmd: super::types::CoordinationCommand,
    ) -> super::outcomes::AppliedCoordinationResult {
        match cmd {
            super::types::CoordinationCommand::ClaimJobOwnership {
                job_id,
                owner_id,
                dag_epoch,
                lease_ticks,
                now_tick,
            } => self.apply_claim_job(position, super::extensions::JobClaimInput {
                job_id,
                owner_id,
                dag_epoch,
                lease_ticks,
                now_tick,
            }),
            super::types::CoordinationCommand::AdvanceJobStage {
                job_id,
                owner_id,
                fence,
                stage_ref,
            } => self.apply_advance_job_stage(super::extensions::AdvanceJobStageInput {
                log_index: position.index,
                term: position.term,
                job_id: &job_id,
                owner_id: &owner_id,
                fence,
                stage_ref,
            }),
            super::types::CoordinationCommand::ReleaseJobOwnership {
                job_id,
                owner_id,
                fence,
            } => self.apply_release_job(position, super::extensions::ReleaseJobInput {
                job_id: &job_id,
                owner_id: &owner_id,
                fence,
            }),
            other => self.apply_core_command(position, other),
        }
    }

    fn apply_expire_tick(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        now_tick: u64,
    ) -> super::outcomes::AppliedCoordinationResult {
        let cmd = molten_coordination_core::replicated::ReplicatedControlCommand::ExpireTick { now_tick };
        let core_expired = match self.core.apply_committed(core_position(position), cmd) {
            Ok(molten_coordination_core::replicated::ReplicatedControlOutcome::TickExpired(s)) => s.total_expired(),
            Ok(_) => 0,
            Err(err) => return super::outcomes::AppliedCoordinationResult::Denied(super::mapping::map_core_error(err)),
        };
        let total_expired = core_expired.saturating_add(self.reap_extra_leases(now_tick));
        super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::TickExpired {
            now_tick,
            total_expired,
        })
    }

    fn apply_core_command(
        &mut self,
        position: molten_raft_core::model::LogPosition,
        core_cmd: super::types::CoordinationCommand,
    ) -> super::outcomes::AppliedCoordinationResult {
        let mapped = super::mapping::map_to_core_command(core_cmd);
        match self.core.apply_committed(core_position(position), mapped) {
            Ok(outcome) => {
                super::outcomes::AppliedCoordinationResult::Applied(super::mapping::map_core_outcome(outcome))
            }
            Err(err) => {
                self.advance_applied_markers(position);
                super::outcomes::AppliedCoordinationResult::Denied(super::mapping::map_core_error(err))
            }
        }
    }

    pub fn encode_snapshot(&self) -> Result<Vec<u8>, String> {
        let snap = PersistedCoordinationSnapshot {
            core_preserves_bytes: self.core.encode_canonical(),
            barriers: self.barriers.clone(),
            services: self.services.clone(),
            jobs: self.jobs.clone(),
            extra_fences: self.extra_fences.clone(),
            extra_sequence: self.extra_sequence,
        };
        serde_json::to_vec(&snap).map_err(|err| format!("encode coordination snapshot: {err}"))
    }

    pub fn decode_snapshot(bytes: &[u8]) -> Result<Self, String> {
        let snap: PersistedCoordinationSnapshot =
            serde_json::from_slice(bytes).map_err(|err| format!("decode coordination snapshot: {err}"))?;
        let core =
            molten_coordination_core::replicated::ReplicatedControlState::decode_canonical(&snap.core_preserves_bytes)
                .map_err(|err| format!("decode core coordination snapshot: {err}"))?;
        Ok(Self {
            core,
            barriers: snap.barriers,
            services: snap.services,
            jobs: snap.jobs,
            extra_fences: snap.extra_fences,
            extra_sequence: snap.extra_sequence,
        })
    }

    pub(super) fn advance_applied_markers(&mut self, position: molten_raft_core::model::LogPosition) {
        if position.index > self.core.last_applied_index {
            self.core.last_applied_index = position.index;
        }
        if position.term > self.core.last_applied_term {
            self.core.last_applied_term = position.term;
        }
    }

    pub(super) fn mint_extra_fence(
        &mut self,
        resource: &str,
        position: molten_raft_core::model::LogPosition,
    ) -> super::types::WireFenceToken {
        let sequence = self.extra_sequence;
        self.extra_sequence = self.extra_sequence.saturating_add(1);
        let token = super::types::WireFenceToken {
            term: position.term,
            log_index: position.index,
            sequence,
        };
        self.extra_fences.insert(resource.to_owned(), token);
        token
    }

    pub(super) fn check_extra_fence(
        &self,
        resource: &str,
        presented: super::types::WireFenceToken,
    ) -> Result<(), super::outcomes::CoordinationDenial> {
        if let Some(&highest) = self.extra_fences.get(resource)
            && presented < highest
        {
            return Err(super::outcomes::CoordinationDenial::StaleFenceToken {
                resource: resource.to_owned(),
                presented,
                highest_known: highest,
            });
        }
        Ok(())
    }

    fn reap_extra_leases(&mut self, now_tick: u64) -> u64 {
        let mut expired = 0_u64;
        self.services.retain(|_, e| {
            e.lease_expires_tick > now_tick || {
                expired = expired.saturating_add(1);
                false
            }
        });
        self.jobs.retain(|_, e| {
            e.lease_expires_tick > now_tick || {
                expired = expired.saturating_add(1);
                false
            }
        });
        expired
    }
}

const fn core_position(
    position: molten_raft_core::model::LogPosition,
) -> molten_coordination_core::replicated::LogEntryPosition {
    molten_coordination_core::replicated::LogEntryPosition {
        log_index: position.index,
        term: position.term,
    }
}
