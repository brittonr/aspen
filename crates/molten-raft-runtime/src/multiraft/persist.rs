//! Per-group Redb effect persistence, outbound scoped frame packaging, and snapshot+suffix
//! dynamic membership recovery for [`super::MultiRaftNodeHost`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use molten_raft_core::identity::ReplicaIdentity as _;

pub(super) struct GroupStorageContext {
    pub(super) store: crate::storage::GroupNamespaceStore,
    pub(super) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) snapshot_bytes: Option<Vec<u8>>,
    pub(super) command_schema_ref: String,
}

/// Persist all durability effects from one stepped group transition into its disjoint Redb
/// namespace before any outbound network frames are emitted.
pub(super) fn persist_step_effects(
    ctx: &mut GroupStorageContext,
    next_state: &molten_raft_core::model::ReplicaState,
    effects: &[molten_raft_core::model::ReplicaEffect],
    transient_snapshot_bytes: Option<&[u8]>,
) -> Result<(), super::types::MultiRaftRuntimeError> {
    let total_entries: usize = effects
        .iter()
        .map(|effect| match effect {
            molten_raft_core::model::ReplicaEffect::PersistEntries { entries: batch, .. } => batch.len(),
            _ => 0,
        })
        .sum();
    let mut truncate_from: Option<u64> = None;
    let mut entries: Vec<molten_raft_core::model::ReplicatedEntry> = Vec::with_capacity(total_entries);
    let mut snapshot_effect: Option<(molten_raft_core::model::ReplicaSnapshot, bool)> = None;
    let mut needs_hard_state = false;

    for effect in effects {
        match effect {
            molten_raft_core::model::ReplicaEffect::PersistEntries {
                truncate_from: tf,
                entries: batch,
            } => {
                if let Some(idx) = tf {
                    truncate_from = Some(truncate_from.map_or(*idx, |prev| prev.min(*idx)));
                }
                entries.extend(batch.iter().cloned());
            }
            molten_raft_core::model::ReplicaEffect::PersistSnapshot {
                snapshot,
                is_suffix_retained,
            } => {
                snapshot_effect = Some((snapshot.clone(), *is_suffix_retained));
                needs_hard_state = true;
            }
            molten_raft_core::model::ReplicaEffect::PersistHardState { .. }
            | molten_raft_core::model::ReplicaEffect::PersistRebuildMarker { .. }
            | molten_raft_core::model::ReplicaEffect::PersistCommit { .. } => {
                needs_hard_state = true;
            }
            _ => {}
        }
    }

    if truncate_from.is_none() && entries.is_empty() && snapshot_effect.is_none() && !needs_hard_state {
        return Ok(());
    }

    let mut config_entries: Vec<molten_raft_core::reconfig::ConfigLogEntry> = Vec::with_capacity(entries.len());
    if let Some(dynamic) = next_state.dynamic_membership.as_ref() {
        for entry in &entries {
            if let Some(cfg_entry) = dynamic.config_log().get(&entry.index) {
                config_entries.push(cfg_entry.clone());
            }
        }
    }

    let snapshot_boundary = next_state.dynamic_membership.as_ref().map(|dyn_mem| dyn_mem.snapshot_boundary());
    let snap_bytes_opt = transient_snapshot_bytes.or(ctx.snapshot_bytes.as_deref());
    let snapshot_tuple = match &snapshot_effect {
        Some((snap, retain_suffix)) => {
            let bytes = snap_bytes_opt.ok_or_else(|| {
                crate::member::RuntimeError::Storage(format!(
                    "missing snapshot bytes for group {} at index {}",
                    ctx.store.table_namespace(),
                    snap.last_included_index
                ))
            })?;
            Some((snap, bytes, *retain_suffix, snapshot_boundary))
        }
        None => None,
    };

    let hard_state = needs_hard_state.then(|| build_hard_state(next_state));
    let batch = crate::storage::GroupStepBatch {
        truncate_from,
        entries: &entries,
        payloads: &ctx.payloads,
        config_entries: &config_entries,
        snapshot: snapshot_tuple,
        hard_state: hard_state.as_ref(),
    };
    let _commits = ctx.store.persist_group_step(&batch)?;
    if let Some(bytes) = transient_snapshot_bytes
        && snapshot_effect.is_some()
    {
        ctx.snapshot_bytes = Some(bytes.to_vec());
    }
    Ok(())
}

/// Package all `ReplicaEffect::Send` envelopes from a step into [`super::types::ScopedWireFrame`]s
/// carrying `(group_id, profile_id, generation)`, command payloads, and dynamic config metadata.
pub(super) fn collect_outbound_frames(
    routing_key: molten_raft_core::multiraft::MultiRaftRoutingKey,
    ctx: &GroupStorageContext,
    next_state: &molten_raft_core::model::ReplicaState,
    effects: &[molten_raft_core::model::ReplicaEffect],
) -> Vec<super::types::ScopedWireFrame> {
    let mut frames = Vec::with_capacity(effects.len());
    for effect in effects {
        let molten_raft_core::model::ReplicaEffect::Send { envelope } = effect else {
            continue;
        };
        let mut command_payloads = std::collections::BTreeMap::new();
        let mut config_entries = Vec::new();
        let mut snapshot_config = None;
        let mut snapshot_bytes = None;

        match &envelope.message {
            molten_raft_core::model::Message::AppendEntries { entries, .. }
            | molten_raft_core::model::Message::RecoveryReport { entries, .. } => {
                for entry in entries {
                    if let Some(bytes) = ctx.payloads.get(&entry.command_ref) {
                        command_payloads.insert(entry.command_ref.clone(), bytes.clone());
                    }
                    if let Some(dynamic) = next_state.dynamic_membership.as_ref()
                        && let Some(cfg_entry) = dynamic.config_log().get(&entry.index)
                    {
                        config_entries.push(cfg_entry.clone());
                    }
                }
            }
            molten_raft_core::model::Message::InstallSnapshot { .. } => {
                if let Some(dynamic) = next_state.dynamic_membership.as_ref() {
                    snapshot_config = Some(dynamic.snapshot_boundary().clone());
                }
                snapshot_bytes = ctx.snapshot_bytes.clone();
            }
            _ => {}
        }

        frames.push(super::types::ScopedWireFrame {
            routing_key,
            envelope: envelope.clone(),
            command_payloads,
            config_entries,
            snapshot_config,
            snapshot_bytes,
        });
    }
    frames
}

pub(super) struct RecoveredGroupRuntime {
    pub(super) replica: molten_raft_core::model::ReplicaState,
    pub(super) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) snapshot_bytes: Option<Vec<u8>>,
}

/// Recover a registered group's [`molten_raft_core::model::ReplicaState`] from its isolated Redb
/// namespace, reconstructing `DynamicMembershipState` deterministically from
/// `SnapshotConfigBoundary` plus every retained suffix
/// [`molten_raft_core::reconfig::ConfigLogEntry`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub(super) fn apply_loaded_group_state(
    mut replica: molten_raft_core::model::ReplicaState,
    loaded: crate::storage::LoadedGroupState,
    initial_config: Option<&molten_raft_core::reconfig::MembershipConfig>,
    min_safe_voters: u32,
    identity: &crate::naming::MoltenRaftIdentity,
) -> Result<RecoveredGroupRuntime, super::types::MultiRaftRuntimeError> {
    let Some(hard) = loaded.hard_state else {
        return Ok(RecoveredGroupRuntime {
            replica,
            payloads: loaded.payloads,
            snapshot_bytes: loaded.snapshot.map(|(_, bytes)| bytes),
        });
    };
    replica.current_term = hard.current_term;
    replica.voted_for = hard.voted_for;
    replica.commit_index = hard.commit_index;
    replica.last_applied = hard.last_applied.max(hard.commit_index);
    replica.log = loaded.log;
    let snapshot_bytes = if let Some((snap, bytes)) = loaded.snapshot {
        replica.snapshot = Some(snap);
        Some(bytes)
    } else {
        None
    };

    if replica.engine_profile.is_dynamic() {
        let boundary = match loaded.snapshot_config {
            Some(boundary) => boundary,
            None => {
                let init_cfg = initial_config.cloned().ok_or_else(|| {
                    super::types::MultiRaftRuntimeError::InvalidGroupConfig(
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
            loaded.config_entries,
            replica.commit_index,
            min_safe_voters,
        )?;
        replica.membership = reconstructed.active_config().to_static_membership();
        replica.member_role =
            reconstructed.role_of(&replica.node_id).unwrap_or(molten_raft_core::model::MemberRole::Learner);
        replica.learners = reconstructed.learner_tracker().progress.clone();
        replica.dynamic_membership = Some(reconstructed);
    }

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
        .map_err(|err| crate::member::RuntimeError::Storage(format!("recovered timer ref: {err:?}")))?;

    if let Some(cause) = hard.rebuild_cause {
        let round_ref =
            crate::naming::labeled_ref("multiraft-rebuild", &format!("{}-{}", replica.node_id, replica.current_term));
        replica = molten_raft_core::transition::begin_rebuild(&replica, cause.into(), round_ref, identity)?;
    } else {
        molten_raft_core::transition::validate_recovered_replica_state(&replica, identity)?;
    }

    Ok(RecoveredGroupRuntime {
        replica,
        payloads: loaded.payloads,
        snapshot_bytes,
    })
}

fn build_hard_state(state: &molten_raft_core::model::ReplicaState) -> crate::storage::PersistedHardState {
    let rebuild_cause = match &state.rejoin {
        molten_raft_core::model::ReplicaRejoin::Rebuilding(rebuild) => {
            Some(crate::storage::PersistedRebuildCause::from(rebuild.cause))
        }
        molten_raft_core::model::ReplicaRejoin::VoteFenced { .. } => {
            Some(crate::storage::PersistedRebuildCause::Detected)
        }
        molten_raft_core::model::ReplicaRejoin::Voter | molten_raft_core::model::ReplicaRejoin::Recovering(_) => None,
    };
    crate::storage::PersistedHardState {
        current_term: state.current_term,
        voted_for: state.voted_for.clone(),
        commit_index: state.commit_index,
        last_applied: state.last_applied,
        highest_fencing_token: 0,
        recovery_required: matches!(state.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
        rebuild_cause,
        seeded: true,
        is_bootstrap_seed: false,
        applied_commits: 0,
        term_start_index: None,
        term_start_entry_ref: None,
        term_fencing_token: None,
    }
}
