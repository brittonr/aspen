mod acceptance;
pub(in super::super) mod flow;
mod paging;
pub(super) mod rebuild;
mod recovery;

pub use acceptance::*;
pub use rebuild::*;

use super::*;

/// The last compaction step a snapshot persistence carries out; `None` stops after the snapshot
/// itself. Production persistence runs every step; tests stop earlier to model a crash between two
/// durable steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CompactionStep {
    BaseStarted,
    BaseEntriesWritten(usize),
    BaseWritten,
    SnapshotsRetired,
    RecordsTruncated,
}

#[derive(Debug)]
pub struct RedbReplicaPort {
    adapter: crate::fabric_durability::RedbDurableStateAdapter,
    durable_log_ref: String,
    snapshot_store_ref: String,
    retention_authority_ref: Option<String>,
}

impl RedbReplicaPort {
    pub fn new(
        adapter: crate::fabric_durability::RedbDurableStateAdapter,
        refs: ReplicaStorageRefs,
    ) -> crate::failures::Result<Self> {
        crate::codec::validate_content_ref(&refs.durable_log_ref)?;
        crate::codec::validate_content_ref(&refs.snapshot_store_ref)?;
        Ok(Self {
            adapter,
            durable_log_ref: refs.durable_log_ref,
            snapshot_store_ref: refs.snapshot_store_ref,
            retention_authority_ref: None,
        })
    }

    /// Admit compaction of snapshot-covered records under the namespace's explicit retention
    /// authority. Without it, snapshots are persisted but no record or snapshot is ever removed, so
    /// the durable namespace's record and snapshot limits bound the replica's lifetime.
    // r[impl molten.consensus.durable_log_compaction]
    pub fn with_retention_authority(mut self, authority_ref: String) -> crate::failures::Result<Self> {
        crate::codec::validate_content_ref(&authority_ref)?;
        if self.adapter.state().descriptor.retention_authority_ref.as_deref() != Some(authority_ref.as_str()) {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft retention authority does not match the durable namespace",
            ));
        }
        self.retention_authority_ref = Some(authority_ref);
        Ok(self)
    }

    pub const fn adapter(&self) -> &crate::fabric_durability::RedbDurableStateAdapter {
        &self.adapter
    }

    pub fn durable_log_ref(&self) -> &str {
        &self.durable_log_ref
    }

    pub fn snapshot_store_ref(&self) -> &str {
        &self.snapshot_store_ref
    }

    /// The rejoin admission of this replica's storage, as a readback.
    ///
    /// Storage that serves admits the replica as a voter. Storage that is
    /// quarantined, repaired, or uncertain admits nothing on local facts alone:
    /// it needs protocol reconciliation, log or snapshot validation, current
    /// membership, and a resolved term and vote first. Startup carries this
    /// admission into the live peer-query protocol before enabling voting.
    // r[impl molten.consensus.repair_admission]
    pub fn storage_admission(&self) -> molten_core::consensus_recovery::RepairAdmission {
        let is_serving = self.adapter.health() == crate::fabric_durability::AdapterHealth::Serving;
        molten_core::consensus_recovery::admit_repaired_participant(
            &molten_core::consensus_recovery::RepairAdmissionInput {
                is_persistent_state_suspect: !is_serving || self.adapter.is_repair_observed(),
                is_storage_serving: is_serving,
                is_protocol_reconciled: false,
                is_log_or_snapshot_validated: false,
                is_membership_current: false,
                hard_state: molten_core::consensus_recovery::HardStateDecision::KeepLocal,
                current_term: 0,
            },
        )
    }

    /// Explicitly reconcile storage that a local repair reopened, by its own
    /// consistency, so startup recovery can read it. The repair stays
    /// recorded, and `storage_admission` keeps reporting the store as suspect.
    // r[impl molten.fabric_durability.adapter_quarantine]
    pub fn reconcile_repaired_storage(self) -> crate::failures::Result<Self> {
        let Self {
            adapter,
            durable_log_ref,
            snapshot_store_ref,
            retention_authority_ref,
        } = self;
        Ok(Self {
            adapter: adapter.reconcile_repaired_on_open()?,
            durable_log_ref,
            snapshot_store_ref,
            retention_authority_ref,
        })
    }

    pub fn plan_recovery(&self, start_plan: ReplicaStartPlan) -> crate::failures::Result<ReplicaPlan> {
        if self.adapter.health() != crate::fabric_durability::AdapterHealth::Serving {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft recovery requires reopened serving storage",
            ));
        }
        if !self.adapter.state().buffered_log.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft recovery denies while buffered durability records remain",
            ));
        }
        let snapshot = self.recovery_snapshot()?;
        let mut recovery = plan_replica(
            start_plan,
            &self.adapter.state().durable_log,
            snapshot.as_ref().map(|(bytes, _)| bytes.as_slice()),
            snapshot.as_ref().and_then(|(_, coverage)| *coverage),
        )?;
        if self.storage_admission().role != Some(molten_core::consensus_recovery::RejoinRole::Voter)
            && !matches!(recovery.start_plan.state.rejoin, ReplicaRejoin::Rebuilding(_))
        {
            let state = &mut recovery.start_plan.state;
            state.rejoin = ReplicaRejoin::Recovering(RecoveryRound {
                round_ref: state.active_election_timer_ref.clone(),
                fence_term: None,
                peers: std::collections::BTreeMap::new(),
            });
            if !matches!(
                recovery.start_plan.initial_effects.first(),
                Some(ReplicaEffect::PersistHardState {
                    is_recovery_required: true,
                    ..
                })
            ) {
                recovery.start_plan.initial_effects.insert(0, ReplicaEffect::PersistHardState {
                    term: state.current_term,
                    voted_for: state.voted_for.clone(),
                    is_recovery_required: true,
                });
            }
            recovery.recovery_ref =
                crate::codec::canonical_hash(&crate::codec::record("raft-peer-recovery-required-v1", vec![
                    crate::codec::string(&recovery.recovery_ref),
                    crate::codec::string(&state.active_election_timer_ref),
                ]))?;
        }
        rebuild::renew_round(&mut recovery.start_plan.state)?;
        debug_assert_eq!(self.adapter.health(), crate::fabric_durability::AdapterHealth::Serving);
        debug_assert!(!recovery.recovery_ref.is_empty());
        Ok(recovery)
    }

    fn append_value(
        &mut self,
        value: preserves::IOValue,
        durability: crate::fabric_durability::DurabilityLevel,
    ) -> crate::failures::Result<String> {
        self.append_bytes(crate::codec::canonical_bytes(&value)?, durability)
    }

    fn append_bytes(
        &mut self,
        bytes: Vec<u8>,
        durability: crate::fabric_durability::DurabilityLevel,
    ) -> crate::failures::Result<String> {
        let request = append_request(self.adapter.state(), bytes, durability)?;
        Ok(self.adapter.append(&request)?.transition_ref)
    }
}

/// The append of `bytes` as the next log record of `state`'s namespace.
fn append_request(
    state: &crate::fabric_durability::DurableState,
    bytes: Vec<u8>,
    durability: crate::fabric_durability::DurabilityLevel,
) -> crate::failures::Result<crate::fabric_durability::AppendRequest> {
    let value_ref = crate::codec::content_ref_from_bytes(&bytes);
    let descriptor = &state.descriptor;
    let expected_sequence = state.next_log_sequence().map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("live Raft durable sequence denied: {error:?}"))
    })?;
    Ok(crate::fabric_durability::AppendRequest {
        adapter_id: descriptor.adapter_id.clone(),
        namespace_id: descriptor.namespace_id.clone(),
        generation: descriptor.generation,
        expected_sequence,
        value: bytes,
        value_ref,
        durability,
    })
}

impl ReplicaDurabilityEffects for RedbReplicaPort {
    fn persist_rebuild_marker(&mut self, rebuild: Option<RebuildCause>) -> crate::failures::Result<String> {
        self.append_rebuild_marker(rebuild)
    }

    fn persist_hard_state(
        &mut self,
        term: u64,
        voted_for: Option<&str>,
        recovery: HardStateRecovery,
    ) -> crate::failures::Result<String> {
        let vote = voted_for.map_or_else(
            || crate::codec::record("none", Vec::new()),
            |voter| crate::codec::record("some", vec![crate::codec::string(voter)]),
        );
        self.append_value(
            crate::codec::record("raft-hard-state-v2", vec![
                crate::codec::u64_value(term),
                vote,
                crate::codec::bool_value(crate::codec::BooleanAtom::from(recovery.is_required())),
            ]),
            crate::fabric_durability::DurabilityLevel::MachineLoss,
        )
    }

    fn persist_entries(
        &mut self,
        truncate_from: Option<u64>,
        entries: &[ReplicatedEntry],
    ) -> crate::failures::Result<String> {
        let max_bytes = self.adapter.profile().profile.max_operation_bytes;
        let pages = paging::mutation_pages(truncate_from, entries, max_bytes)?;
        self.append_pages(pages, crate::fabric_durability::DurabilityLevel::Buffered)
    }

    fn flush_log(&mut self, through_index: u64) -> crate::failures::Result<String> {
        self.append_value(
            crate::codec::record("raft-log-flush-v1", vec![crate::codec::u64_value(through_index)]),
            crate::fabric_durability::DurabilityLevel::Buffered,
        )?;
        let generation = self.adapter.state().descriptor.generation;
        Ok(self
            .adapter
            .flush(generation, crate::fabric_durability::DurabilityLevel::MachineLoss)?
            .transition_ref)
    }

    fn persist_commit(&mut self, through_index: u64) -> crate::failures::Result<String> {
        if through_index == INITIAL_COMMIT_INDEX {
            return Err(crate::failures::Failure::invalid_harness("live Raft commit boundary must be positive"));
        }
        self.append_value(
            crate::codec::record("raft-commit-boundary-v1", vec![crate::codec::u64_value(through_index)]),
            crate::fabric_durability::DurabilityLevel::MachineLoss,
        )
    }

    fn persist_snapshot(
        &mut self,
        snapshot: &ReplicaSnapshot,
        suffix_retention: SuffixRetention,
        retained: &ReplicaRetainedState<'_>,
    ) -> crate::failures::Result<String> {
        let stop = Some(CompactionStep::RecordsTruncated);
        flow::persist_snapshot_through(self, snapshot, suffix_retention.is_retained(), retained, stop)
    }
}

pub(super) fn snapshot_value(snapshot: &ReplicaSnapshot) -> preserves::IOValue {
    crate::codec::record("raft-replica-snapshot-v1", vec![
        crate::codec::string(&snapshot.snapshot_ref),
        crate::codec::string(&snapshot.group_binding_ref),
        crate::codec::string(&snapshot.membership_ref),
        crate::codec::u64_value(snapshot.config_epoch),
        crate::codec::u64_value(snapshot.fencing_epoch),
        crate::codec::u64_value(snapshot.last_included_index),
        crate::codec::u64_value(snapshot.last_included_term),
        crate::codec::string(&snapshot.application_state_ref),
        crate::codec::sequence(
            snapshot
                .completed_requests
                .iter()
                .map(|(request_ref, index)| {
                    crate::codec::record("completed-request", vec![
                        crate::codec::string(request_ref),
                        crate::codec::u64_value(*index),
                    ])
                })
                .collect(),
        ),
    ])
}
