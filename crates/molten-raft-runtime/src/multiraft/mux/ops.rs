//! Snapshot, learner catch-up, read-barrier, and rebuild operations for
//! [`super::MultiRaftNodeHost`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

impl super::MultiRaftNodeHost {
    /// Extract a verifiable [`super::super::catchup::LearnerSnapshotBundle`] from this host's
    /// persisted snapshot on `group_id`.
    pub fn export_learner_snapshot_bundle(
        &self,
        group_id: molten_raft_core::multiraft::MultiRaftGroupId,
    ) -> Result<super::super::catchup::LearnerSnapshotBundle, super::super::types::MultiRaftRuntimeError> {
        let state = self.router.group_state(group_id).ok_or(super::unknown_group(group_id))?;
        let bytes = self.groups.get(&group_id).and_then(|ctx| ctx.snapshot_bytes.as_deref());
        super::super::catchup::extract_learner_snapshot_bundle(state, bytes)
    }

    /// Install a verified learner snapshot bundle onto a non-voting learner group replica.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn install_verified_learner_snapshot(
        &mut self,
        group_id: molten_raft_core::multiraft::MultiRaftGroupId,
        leader_state: &molten_raft_core::model::ReplicaState,
        bundle: &super::super::catchup::LearnerSnapshotBundle,
    ) -> Result<
        (super::super::catchup::LearnerCatchUpReceipt, super::super::types::MultiRaftStepReport),
        super::super::types::MultiRaftRuntimeError,
    > {
        let learner_id = self
            .router
            .group_state(group_id)
            .map(|state| state.node_id.clone())
            .ok_or(super::unknown_group(group_id))?;
        let (event, receipt) = super::super::catchup::build_learner_install_event(leader_state, &learner_id, bundle)?;
        let report = self.step_group_with_snapshot(group_id, event, Some(&bundle.bytes))?;
        Ok((receipt, report))
    }

    /// Capture a durable group snapshot with its `SnapshotConfigBoundary` and persist it
    /// atomically.
    pub fn create_group_snapshot(
        &mut self,
        group_id: molten_raft_core::multiraft::MultiRaftGroupId,
        snapshot_bytes: Vec<u8>,
    ) -> Result<super::super::types::MultiRaftStepReport, super::super::types::MultiRaftRuntimeError> {
        let application_state_ref = crate::naming::content_ref_bytes(&snapshot_bytes);
        self.step_group_with_snapshot(
            group_id,
            molten_raft_core::model::ReplicaEvent::CreateSnapshot { application_state_ref },
            Some(&snapshot_bytes),
        )
    }

    /// Evaluate a Raft read barrier on `group_id`, explicitly denying `ReadMode::Lease`
    /// fail-closed.
    pub fn read_index(
        &mut self,
        group_id: molten_raft_core::multiraft::MultiRaftGroupId,
        request_ref: String,
        mode: molten_raft_core::model::ReadMode,
    ) -> Result<super::super::types::MultiRaftStepReport, super::super::types::MultiRaftRuntimeError> {
        if mode == molten_raft_core::model::ReadMode::Lease {
            return Err(super::super::types::MultiRaftRuntimeError::UnsupportedReadMode {
                mode,
                reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions".to_owned(),
            });
        }
        self.step_group(group_id, molten_raft_core::model::ReplicaEvent::Read { request_ref, mode })
    }

    /// Advance a rebuilding dynamic member's authoritative committed configuration `C_auth` past
    /// a removed voter using a verified [`molten_raft_core::reconfig::CommittedRemovalProof`].
    pub fn advance_rebuild_config(
        &mut self,
        group_id: molten_raft_core::multiraft::MultiRaftGroupId,
        proof: molten_raft_core::reconfig::CommittedRemovalProof,
    ) -> Result<super::super::types::MultiRaftStepReport, super::super::types::MultiRaftRuntimeError> {
        self.step_group(group_id, molten_raft_core::model::ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(proof),
        })
    }
}
