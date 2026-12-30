//! Deterministic Raft state machine combining `molten-coordination-core::replicated` with
//! distributed barriers, service registries, and fenced Job DAG ownership.
// r[impl molten.coordination.replicated_raft_backend]

use crate::member::RaftStateMachine;

/// Pure deterministic coordination state machine composed over
/// [`molten_coordination_core::replicated::ReplicatedCoordinationState`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplicatedCoordinationMachine {
    pub(super) core: molten_coordination_core::replicated::ReplicatedCoordinationState,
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
            core: molten_coordination_core::replicated::ReplicatedCoordinationState::new(),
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
        let locks = self
            .core
            .locks
            .iter()
            .map(|(k, v)| {
                (k.clone(), (v.owner.clone(), super::types::WireFenceToken::from(v.fence), v.lease_expires_tick))
            })
            .collect();
        let elections = self
            .core
            .elections
            .iter()
            .map(|(k, v)| {
                (k.clone(), (v.leader.clone(), super::types::WireFenceToken::from(v.fence), v.lease_expires_tick))
            })
            .collect();
        super::outcomes::CoordinationSnapshotView {
            last_applied_index: self.core.last_applied_index,
            last_applied_term: self.core.last_applied_term,
            logical_tick: self.core.logical_tick,
            locks,
            counters: self.core.counters.clone(),
            elections,
            services: self.services.clone(),
            barriers: self.barriers.clone(),
            jobs: self.jobs.clone(),
        }
    }

    /// Deterministically apply one committed Raft log entry `(log_index, term, command)`.
    pub fn apply_committed(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: super::types::CoordinationCommand,
    ) -> super::outcomes::AppliedCoordinationResult {
        match cmd {
            super::types::CoordinationCommand::ExpireTick { now_tick } => {
                let core_res = self.core.apply_committed(
                    log_index,
                    term,
                    molten_coordination_core::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick },
                );
                let core_expired = match core_res {
                    Ok(molten_coordination_core::replicated::ReplicatedCoordinationOutcome::TickExpired(summary)) => {
                        summary.total_expired()
                    }
                    Ok(_) => 0,
                    Err(err) => {
                        return super::outcomes::AppliedCoordinationResult::Denied(super::mapping::map_core_error(err));
                    }
                };
                let extra_expired = self.reap_extra_leases(now_tick);
                super::outcomes::AppliedCoordinationResult::Applied(super::outcomes::CoordinationOutcome::TickExpired {
                    now_tick,
                    total_expired: core_expired.saturating_add(extra_expired),
                })
            }
            super::types::CoordinationCommand::ArriveBarrier {
                barrier_id,
                participant_id,
                required_participants,
            } => self.apply_barrier(log_index, term, barrier_id, participant_id, required_participants),
            super::types::CoordinationCommand::RegisterService {
                service_id,
                instance_id,
                endpoint_ref,
                metadata,
                lease_ticks,
                now_tick,
            } => self.apply_register_service(log_index, term, super::extensions::ServiceRegistrationInput {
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
            } => self.apply_deregister_service(log_index, term, &service_id, &instance_id, fence),
            super::types::CoordinationCommand::ClaimJobOwnership {
                job_id,
                owner_id,
                dag_epoch,
                lease_ticks,
                now_tick,
            } => self.apply_claim_job(log_index, term, super::extensions::JobClaimInput {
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
                log_index,
                term,
                job_id: &job_id,
                owner_id: &owner_id,
                fence,
                stage_ref,
            }),
            super::types::CoordinationCommand::ReleaseJobOwnership {
                job_id,
                owner_id,
                fence,
            } => self.apply_release_job(log_index, term, &job_id, &owner_id, fence),
            core_cmd => {
                let mapped = super::mapping::map_to_core_command(core_cmd);
                match self.core.apply_committed(log_index, term, mapped) {
                    Ok(outcome) => {
                        super::outcomes::AppliedCoordinationResult::Applied(super::mapping::map_core_outcome(outcome))
                    }
                    Err(err) => {
                        self.advance_applied_markers(log_index, term);
                        super::outcomes::AppliedCoordinationResult::Denied(super::mapping::map_core_error(err))
                    }
                }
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
        let core = molten_coordination_core::replicated::ReplicatedCoordinationState::decode_canonical(
            &snap.core_preserves_bytes,
        )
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

    pub(super) fn advance_applied_markers(&mut self, log_index: u64, term: u64) {
        if log_index > self.core.last_applied_index {
            self.core.last_applied_index = log_index;
        }
        if term > self.core.last_applied_term {
            self.core.last_applied_term = term;
        }
    }

    pub(super) fn mint_extra_fence(
        &mut self,
        resource: &str,
        term: u64,
        log_index: u64,
    ) -> super::types::WireFenceToken {
        let sequence = self.extra_sequence;
        self.extra_sequence = self.extra_sequence.saturating_add(1);
        let token = super::types::WireFenceToken {
            term,
            log_index,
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
        self.services.retain(|_, entry| {
            let is_active = entry.lease_expires_tick > now_tick;
            if !is_active {
                expired = expired.saturating_add(1);
            }
            is_active
        });
        self.jobs.retain(|_, entry| {
            let is_active = entry.lease_expires_tick > now_tick;
            if !is_active {
                expired = expired.saturating_add(1);
            }
            is_active
        });
        expired
    }
}

/// Thread-safe [`RaftStateMachine`] adapter wrapping [`ReplicatedCoordinationMachine`].
// r[impl molten.coordination.replicated_raft_backend]
#[derive(Debug, Default)]
pub struct ReplicatedCoordinationStateMachine {
    inner: std::sync::Mutex<ReplicatedCoordinationMachine>,
}

impl ReplicatedCoordinationStateMachine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: std::sync::Mutex::new(ReplicatedCoordinationMachine::new()),
        }
    }

    pub fn snapshot_view(&self) -> Result<super::outcomes::CoordinationSnapshotView, String> {
        let guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        Ok(guard.snapshot_view())
    }
}

impl RaftStateMachine for ReplicatedCoordinationStateMachine {
    fn apply(&self, log_index: u64, term: u64, _fencing_token: u64, payload: &[u8]) -> Result<Vec<u8>, String> {
        let cmd: super::types::CoordinationCommand =
            serde_json::from_slice(payload).map_err(|err| format!("decode coordination command: {err}"))?;
        let mut guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        let applied = guard.apply_committed(log_index, term, cmd);
        serde_json::to_vec(&applied).map_err(|err| format!("encode coordination outcome: {err}"))
    }

    fn create_snapshot(&self) -> Result<Vec<u8>, String> {
        let guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        guard.encode_snapshot()
    }

    fn install_snapshot(
        &self,
        _last_included_index: u64,
        _last_included_term: u64,
        bytes: &[u8],
    ) -> Result<(), String> {
        let restored = ReplicatedCoordinationMachine::decode_snapshot(bytes)?;
        let mut guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        *guard = restored;
        Ok(())
    }
}
