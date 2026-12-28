//! Verified non-voting learner snapshot + log-tail catch-up for `live-raft-dynamic-v1`.
//!
//! Ensures every learner snapshot blob matches its content-addressed BLAKE3 digest
//! (`application_state_ref`) and `SnapshotConfigBoundary` before installation, and verifies
//! learner catch-up progress before admitting [`ConfigChange::PromoteVoter`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use molten_raft_core::model::Message;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::model::ReplicaMessageEnvelope;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::reconfig::SnapshotConfigBoundary;

use super::types::MultiRaftRuntimeError;
use crate::identity::content_ref_bytes;
use crate::wire::MAX_SNAPSHOT_BYTES;

/// Content-addressed snapshot bundle transferred to a catching-up non-voting learner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearnerSnapshotBundle {
    pub snapshot: ReplicaSnapshot,
    pub boundary: SnapshotConfigBoundary,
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
) -> Result<LearnerCatchUpReceipt, MultiRaftRuntimeError> {
    if bundle.bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err(MultiRaftRuntimeError::LearnerSnapshotTooLarge {
            bytes: bundle.bytes.len(),
            max_bytes: MAX_SNAPSHOT_BYTES,
        });
    }
    let actual_ref = content_ref_bytes(&bundle.bytes);
    if actual_ref != bundle.snapshot.application_state_ref {
        return Err(MultiRaftRuntimeError::LearnerSnapshotDigestMismatch {
            expected: bundle.snapshot.application_state_ref.clone(),
            actual: actual_ref,
        });
    }
    if bundle.boundary.last_included_index != bundle.snapshot.last_included_index
        || bundle.boundary.last_included_term != bundle.snapshot.last_included_term
    {
        return Err(MultiRaftRuntimeError::LearnerSnapshotBoundaryMismatch {
            reason: "snapshot boundary index/term differs from ReplicaSnapshot".to_owned(),
        });
    }
    if bundle.boundary.config.config_epoch != bundle.snapshot.config_epoch
        || bundle.boundary.config.config_ref != bundle.snapshot.membership_ref
    {
        return Err(MultiRaftRuntimeError::LearnerSnapshotBoundaryMismatch {
            reason: "snapshot boundary config epoch/ref differs from ReplicaSnapshot".to_owned(),
        });
    }
    if bundle.boundary.config.role_of(learner_id).is_none() {
        return Err(MultiRaftRuntimeError::LearnerSnapshotBoundaryMismatch {
            reason: format!("learner `{learner_id}` is absent from snapshot configuration boundary"),
        });
    }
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

/// Build a verified [`ReplicaEvent::DynamicMessage`] carrying `InstallSnapshot` and its
/// `SnapshotConfigBoundary` from leader `leader_state` to learner `learner_id`.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn build_learner_install_event(
    leader_state: &ReplicaState,
    learner_id: &str,
    bundle: &LearnerSnapshotBundle,
) -> Result<(ReplicaEvent, LearnerCatchUpReceipt), MultiRaftRuntimeError> {
    let receipt = verify_learner_snapshot_bundle(learner_id, bundle)?;
    let envelope = ReplicaMessageEnvelope {
        group_binding_ref: leader_state.profile.group_binding_ref.clone(),
        service_generation: leader_state.profile.service_generation,
        from: leader_state.node_id.clone(),
        to: learner_id.to_owned(),
        message: Message::InstallSnapshot {
            term: leader_state.current_term,
            leader_id: leader_state.node_id.clone(),
            snapshot: Box::new(bundle.snapshot.clone()),
            config_epoch: bundle.boundary.config.config_epoch,
            fencing_epoch: leader_state.profile.fencing_epoch,
        },
    };
    let event = ReplicaEvent::DynamicMessage {
        envelope,
        config_entries: Vec::new(),
        snapshot_config: Some(Box::new(bundle.boundary.clone())),
    };
    Ok((event, receipt))
}

/// Extract a verifiable [`LearnerSnapshotBundle`] from persisted group state + snapshot bytes.
pub fn extract_learner_snapshot_bundle(
    state: &ReplicaState,
    snapshot_bytes: Option<&[u8]>,
) -> Result<LearnerSnapshotBundle, MultiRaftRuntimeError> {
    let snapshot = state
        .snapshot
        .clone()
        .ok_or_else(|| MultiRaftRuntimeError::InvalidGroupConfig("group has no persisted snapshot".to_owned()))?;
    let boundary = state
        .dynamic_membership
        .as_ref()
        .ok_or_else(|| MultiRaftRuntimeError::InvalidGroupConfig("group lacks dynamic membership".to_owned()))?
        .snapshot_boundary()
        .clone();
    let bytes = snapshot_bytes
        .ok_or_else(|| MultiRaftRuntimeError::InvalidGroupConfig("group snapshot bytes unavailable".to_owned()))?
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
    leader_state: &ReplicaState,
    learner_id: &str,
) -> Result<(), MultiRaftRuntimeError> {
    let dynamic = leader_state.dynamic_membership.as_ref().ok_or_else(|| {
        MultiRaftRuntimeError::InvalidGroupConfig("leader lacks dynamic membership tracker".to_owned())
    })?;
    let progress = dynamic.learner_tracker().progress.get(learner_id);
    if dynamic.learner_tracker().is_caught_up(learner_id) {
        return Ok(());
    }
    let match_index = progress.map_or(0, |p| p.match_index);
    Err(MultiRaftRuntimeError::LearnerNotCaughtUp {
        learner_id: learner_id.to_owned(),
        match_index,
        required_index: leader_state.commit_index,
    })
}
