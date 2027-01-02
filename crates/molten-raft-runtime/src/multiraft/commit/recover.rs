//! Snapshot + suffix dynamic membership recovery from group-scoped Redb namespaces.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use molten_raft_core::identity::ReplicaIdentity as _;

pub(in super::super) struct RecoveredGroupState {
    pub(in super::super) replica: molten_raft_core::model::ReplicaState,
    pub(in super::super) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(in super::super) snapshot_bytes: Option<Vec<u8>>,
}

/// Recover a registered group's [`molten_raft_core::model::ReplicaState`] from its isolated Redb
/// namespace, reconstructing `DynamicMembershipState` deterministically from
/// `SnapshotConfigBoundary` plus every retained suffix
/// [`molten_raft_core::reconfig::ConfigLogEntry`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub(in super::super) fn apply_loaded_group_state(
    mut replica: molten_raft_core::model::ReplicaState,
    mut loaded: crate::storage::LoadedGroupState,
    initial_config: Option<&molten_raft_core::reconfig::MembershipConfig>,
    min_safe_voters: u32,
    identity: &crate::naming::ClusterNodeIdentity,
) -> Result<RecoveredGroupState, super::super::types::GroupHostError> {
    let Some(hard) = loaded.hard_state.take() else {
        return Ok(RecoveredGroupState {
            replica,
            payloads: loaded.payloads,
            snapshot_bytes: loaded.snapshot.map(|(_, bytes)| bytes),
        });
    };
    replica.current_term = hard.current_term;
    replica.voted_for = hard.voted_for;
    replica.commit_index = hard.commit_index;
    replica.last_applied = hard.last_applied.max(hard.commit_index);
    replica.log = std::mem::take(&mut loaded.log);
    let snapshot_bytes = loaded.snapshot.take().map(|(snap, bytes)| {
        replica.snapshot = Some(snap);
        bytes
    });

    if replica.engine_profile.is_dynamic() {
        reconstruct_dynamic_membership(&mut replica, &mut loaded, initial_config, min_safe_voters)?;
    }
    rebuild_completed_requests_and_timer(&mut replica, identity)?;

    if let Some(cause) = hard.rebuild_cause {
        let round_ref = crate::naming::labeled_ref(
            crate::naming::RefDomain("multiraft-rebuild"),
            &format!("{}-{}", replica.node_id, replica.current_term),
        );
        replica = molten_raft_core::transition::begin_rebuild(&replica, cause.into(), round_ref, identity)?;
    } else {
        molten_raft_core::transition::validate_recovered_replica_state(&replica, identity)?;
    }

    debug_assert!(replica.last_applied >= replica.commit_index);
    debug_assert!(!replica.active_election_timer_ref.is_empty());
    Ok(RecoveredGroupState {
        replica,
        payloads: loaded.payloads,
        snapshot_bytes,
    })
}

fn reconstruct_dynamic_membership(
    replica: &mut molten_raft_core::model::ReplicaState,
    loaded: &mut crate::storage::LoadedGroupState,
    initial_config: Option<&molten_raft_core::reconfig::MembershipConfig>,
    min_safe_voters: u32,
) -> Result<(), super::super::types::GroupHostError> {
    let boundary = match loaded.snapshot_config.take() {
        Some(boundary) => boundary,
        None => {
            let init_cfg = initial_config.cloned().ok_or_else(|| {
                super::super::types::GroupHostError::InvalidGroupConfig(
                    "dynamic recovery requires initial or snapshot config boundary".to_owned(),
                )
            })?;
            molten_raft_core::reconfig::SnapshotConfigBoundary {
                last_included_index: 0,
                last_included_term: 0,
                config: init_cfg,
            }
        }
    };
    let reconstructed = molten_raft_core::reconfig::DynamicMembershipState::reconstruct(
        boundary,
        std::mem::take(&mut loaded.config_entries),
        replica.commit_index,
        min_safe_voters,
    )?;
    replica.membership = reconstructed.active_config().to_static_membership();
    replica.member_role =
        reconstructed.role_of(&replica.node_id).unwrap_or(molten_raft_core::model::MemberRole::Learner);
    replica.learners = reconstructed.learner_tracker().progress.clone();
    replica.dynamic_membership = Some(reconstructed);
    debug_assert!(replica.dynamic_membership.is_some());
    debug_assert!(!replica.membership.voters.is_empty());
    Ok(())
}

fn rebuild_completed_requests_and_timer(
    replica: &mut molten_raft_core::model::ReplicaState,
    identity: &crate::naming::ClusterNodeIdentity,
) -> Result<(), super::super::types::GroupHostError> {
    let window_floor = replica.last_applied.saturating_sub(replica.profile.request_retention_entries).saturating_add(1);
    let last_applied = replica.last_applied;
    let snapshot_completed = replica.snapshot.iter().flat_map(|snap| {
        snap.completed_requests
            .iter()
            .filter(move |(_, idx)| **idx >= window_floor && **idx <= last_applied)
            .map(|(req, idx)| (req.clone(), *idx))
    });
    let log_completed = replica
        .log
        .iter()
        .filter(move |entry| !entry.is_leader_noop() && entry.index >= window_floor && entry.index <= last_applied)
        .map(|entry| (entry.request_ref.clone(), entry.index));
    replica.completed_requests = snapshot_completed.chain(log_completed).collect();
    replica.active_election_timer_ref = identity
        .election_timer_ref(&molten_raft_core::identity::ElectionTimer {
            group_binding_ref: &replica.profile.group_binding_ref,
            node_id: &replica.node_id,
            service_generation: replica.profile.service_generation,
            term: replica.current_term,
            sequence: replica.election_timer_sequence,
        })
        .map_err(|err| crate::member::NodeError::Storage(format!("recovered timer ref: {err:?}")))?;
    debug_assert!(!replica.active_election_timer_ref.is_empty());
    debug_assert!(replica.completed_requests.values().all(|idx| *idx <= last_applied));
    Ok(())
}
