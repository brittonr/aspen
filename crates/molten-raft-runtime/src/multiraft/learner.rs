//! Verified non-voting learner snapshot + log-tail catch-up for `live-raft-dynamic-v1`.
//!
//! Ensures every learner snapshot blob matches its content-addressed BLAKE3 digest
//! (`application_state_ref`) and `SnapshotConfigBoundary` before installation, and verifies
//! learner catch-up progress before admitting [`ConfigChange::PromoteVoter`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]

/// Content-addressed snapshot bundle transferred to a catching-up non-voting learner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearnerSnapshotBundle {
    pub snapshot: molten_raft_core::model::ReplicaSnapshot,
    pub boundary: molten_raft_core::reconfig::SnapshotConfigBoundary,
    pub bytes: Vec<u8>,
}

/// Receipt proving a learner snapshot bundle passed BLAKE3 digest and boundary verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearnerCatchUpReceipt {
    pub learner_id: String,
    pub last_included_index: u64,
    pub last_included_term: u64,
    pub config_epoch: u64,
    pub config_ref: String,
    pub application_state_ref: String,
    pub byte_len: usize,
}

/// Verify a learner snapshot bundle fail-closed against `MAX_SNAPSHOT_BYTES`, BLAKE3
/// content digest (`application_state_ref`), and `SnapshotConfigBoundary` invariants.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn verify_learner_snapshot_bundle(
    learner_id: &str,
    bundle: &LearnerSnapshotBundle,
) -> Result<LearnerCatchUpReceipt, super::types::GroupHostError> {
    if bundle.bytes.len() > crate::protocol::MAX_SNAPSHOT_BYTES {
        return Err(super::types::GroupHostError::LearnerSnapshotTooLarge {
            bytes: bundle.bytes.len(),
            max_bytes: crate::protocol::MAX_SNAPSHOT_BYTES,
        });
    }
    let actual_ref = crate::naming::content_ref_bytes(&bundle.bytes);
    if actual_ref != bundle.snapshot.application_state_ref {
        return Err(super::types::GroupHostError::LearnerSnapshotDigestMismatch {
            expected: bundle.snapshot.application_state_ref.clone(),
            actual: actual_ref,
        });
    }
    if bundle.boundary.last_included_index != bundle.snapshot.last_included_index
        || bundle.boundary.last_included_term != bundle.snapshot.last_included_term
    {
        return Err(super::types::GroupHostError::LearnerSnapshotBoundaryMismatch {
            reason: "snapshot boundary index/term differs from ReplicaSnapshot".to_owned(),
        });
    }
    if bundle.boundary.config.config_epoch != bundle.snapshot.config_epoch
        || bundle.boundary.config.config_ref != bundle.snapshot.membership_ref
    {
        return Err(super::types::GroupHostError::LearnerSnapshotBoundaryMismatch {
            reason: "snapshot boundary config epoch/ref differs from ReplicaSnapshot".to_owned(),
        });
    }
    if bundle.boundary.config.role_of(learner_id).is_none() {
        return Err(super::types::GroupHostError::LearnerSnapshotBoundaryMismatch {
            reason: format!("learner `{learner_id}` is absent from snapshot configuration boundary"),
        });
    }
    debug_assert!(bundle.bytes.len() <= crate::protocol::MAX_SNAPSHOT_BYTES);
    debug_assert_eq!(actual_ref, bundle.snapshot.application_state_ref);
    Ok(LearnerCatchUpReceipt {
        learner_id: learner_id.to_owned(),
        last_included_index: bundle.snapshot.last_included_index,
        last_included_term: bundle.snapshot.last_included_term,
        config_epoch: bundle.boundary.config.config_epoch,
        config_ref: bundle.boundary.config.config_ref.clone(),
        application_state_ref: actual_ref,
        byte_len: bundle.bytes.len(),
    })
}

/// Build a verified [`molten_raft_core::model::ReplicaEvent::DynamicMessage`] carrying
/// `InstallSnapshot` and its `SnapshotConfigBoundary` from leader `leader_state` to learner
/// `learner_id`.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn build_learner_install_event(
    leader_state: &molten_raft_core::model::ReplicaState,
    learner_id: &str,
    bundle: &LearnerSnapshotBundle,
) -> Result<(molten_raft_core::model::ReplicaEvent, LearnerCatchUpReceipt), super::types::GroupHostError> {
    let receipt = verify_learner_snapshot_bundle(learner_id, bundle)?;
    let envelope = molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: leader_state.profile.group_binding_ref.clone(),
        service_generation: leader_state.profile.service_generation,
        from: leader_state.node_id.clone(),
        to: learner_id.to_owned(),
        message: molten_raft_core::model::Message::InstallSnapshot {
            term: leader_state.current_term,
            leader_id: leader_state.node_id.clone(),
            snapshot: Box::new(bundle.snapshot.clone()),
            config_epoch: bundle.boundary.config.config_epoch,
            fencing_epoch: leader_state.profile.fencing_epoch,
        },
    };
    let event = molten_raft_core::model::ReplicaEvent::DynamicMessage {
        envelope,
        config_entries: Vec::new(),
        snapshot_config: Some(Box::new(bundle.boundary.clone())),
    };
    debug_assert_eq!(receipt.learner_id, learner_id);
    debug_assert_eq!(receipt.byte_len, bundle.bytes.len());
    Ok((event, receipt))
}

/// Extract a verifiable [`LearnerSnapshotBundle`] from persisted group state + snapshot bytes.
pub fn extract_learner_snapshot_bundle(
    state: &molten_raft_core::model::ReplicaState,
    snapshot_bytes: Option<&[u8]>,
) -> Result<LearnerSnapshotBundle, super::types::GroupHostError> {
    let snapshot = state.snapshot.clone().ok_or_else(|| {
        super::types::GroupHostError::InvalidGroupConfig("group has no persisted snapshot".to_owned())
    })?;
    let boundary = state
        .dynamic_membership
        .as_ref()
        .ok_or_else(|| super::types::GroupHostError::InvalidGroupConfig("group lacks dynamic membership".to_owned()))?
        .snapshot_boundary()
        .clone();
    let bytes = snapshot_bytes
        .ok_or_else(|| super::types::GroupHostError::InvalidGroupConfig("group snapshot bytes unavailable".to_owned()))?
        .to_vec();
    Ok(LearnerSnapshotBundle {
        snapshot,
        boundary,
        bytes,
    })
}

/// Verify that `learner_id` is tracked as caught up on `leader_state` before voter promotion.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn ensure_learner_caught_up_for_promotion(
    leader_state: &molten_raft_core::model::ReplicaState,
    learner_id: &str,
) -> Result<(), super::types::GroupHostError> {
    let dynamic = leader_state.dynamic_membership.as_ref().ok_or_else(|| {
        super::types::GroupHostError::InvalidGroupConfig("leader lacks dynamic membership tracker".to_owned())
    })?;
    let progress = dynamic.learner_tracker().progress.get(learner_id);
    if dynamic.learner_tracker().is_caught_up(learner_id) {
        return Ok(());
    }
    let match_index = progress.map_or(0, |p| p.match_index);
    Err(super::types::GroupHostError::LearnerNotCaughtUp {
        learner_id: learner_id.to_owned(),
        match_index,
        required_index: leader_state.commit_index,
    })
}
