//! Per-group Redb effect persistence, outbound scoped frame packaging, and snapshot+suffix
//! dynamic membership recovery for [`super::MultiRaftNodeHost`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use std::collections::BTreeMap;

use molten_raft_core::identity::ElectionTimer;
use molten_raft_core::identity::ReplicaIdentity as _;
use molten_raft_core::model::MemberRole;
use molten_raft_core::model::Message;
use molten_raft_core::model::ReplicaEffect;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::model::ReplicatedEntry;
use molten_raft_core::multiraft::MultiRaftRoutingKey;
use molten_raft_core::reconfig::ConfigLogEntry;
use molten_raft_core::reconfig::DynamicMembershipState;
use molten_raft_core::reconfig::MembershipConfig;
use molten_raft_core::reconfig::SnapshotConfigBoundary;
use molten_raft_core::transition::begin_rebuild;
use molten_raft_core::transition::validate_recovered_replica_state;

use super::types::MultiRaftRuntimeError;
use super::types::ScopedWireFrame;
use crate::identity::MoltenRaftIdentity;
use crate::identity::labeled_ref;
use crate::node::RuntimeError;
use crate::store::GroupNamespaceStore;
use crate::store::GroupStepBatch;
use crate::store::LoadedGroupState;
use crate::store::PersistedHardState;
use crate::store::PersistedRebuildCause;

pub(super) struct GroupStorageContext {
    pub(super) store: GroupNamespaceStore,
    pub(super) payloads: BTreeMap<String, Vec<u8>>,
    pub(super) snapshot_bytes: Option<Vec<u8>>,
    pub(super) command_schema_ref: String,
}

/// Persist all durability effects from one stepped group transition into its disjoint Redb
/// namespace before any outbound network frames are emitted.
pub(super) fn persist_step_effects(
    ctx: &mut GroupStorageContext,
    next_state: &ReplicaState,
    effects: &[ReplicaEffect],
    transient_snapshot_bytes: Option<&[u8]>,
) -> Result<(), MultiRaftRuntimeError> {
    let total_entries: usize = effects
        .iter()
        .map(|effect| match effect {
            ReplicaEffect::PersistEntries { entries: batch, .. } => batch.len(),
            _ => 0,
        })
        .sum();
    let mut truncate_from: Option<u64> = None;
    let mut entries: Vec<ReplicatedEntry> = Vec::with_capacity(total_entries);
    let mut snapshot_effect: Option<(ReplicaSnapshot, bool)> = None;
    let mut needs_hard_state = false;

    for effect in effects {
        match effect {
            ReplicaEffect::PersistEntries {
                truncate_from: tf,
                entries: batch,
            } => {
                if let Some(idx) = tf {
                    truncate_from = Some(truncate_from.map_or(*idx, |prev| prev.min(*idx)));
                }
                entries.extend(batch.iter().cloned());
            }
            ReplicaEffect::PersistSnapshot {
                snapshot,
                is_suffix_retained,
            } => {
                snapshot_effect = Some((snapshot.clone(), *is_suffix_retained));
                needs_hard_state = true;
            }
            ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistCommit { .. } => {
                needs_hard_state = true;
            }
            _ => {}
        }
    }

    if truncate_from.is_none() && entries.is_empty() && snapshot_effect.is_none() && !needs_hard_state {
        return Ok(());
    }

    let mut config_entries: Vec<ConfigLogEntry> = Vec::with_capacity(entries.len());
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
                RuntimeError::Storage(format!(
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
    let batch = GroupStepBatch {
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

/// Package all `ReplicaEffect::Send` envelopes from a step into [`ScopedWireFrame`]s carrying
/// `(group_id, profile_id, generation)`, command payloads, and dynamic config metadata.
pub(super) fn collect_outbound_frames(
    routing_key: MultiRaftRoutingKey,
    ctx: &GroupStorageContext,
    next_state: &ReplicaState,
    effects: &[ReplicaEffect],
) -> Vec<ScopedWireFrame> {
    let mut frames = Vec::with_capacity(effects.len());
    for effect in effects {
        let ReplicaEffect::Send { envelope } = effect else {
            continue;
        };
        let mut command_payloads = BTreeMap::new();
        let mut config_entries = Vec::new();
        let mut snapshot_config = None;
        let mut snapshot_bytes = None;

        match &envelope.message {
            Message::AppendEntries { entries, .. } | Message::RecoveryReport { entries, .. } => {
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
            Message::InstallSnapshot { .. } => {
                if let Some(dynamic) = next_state.dynamic_membership.as_ref() {
                    snapshot_config = Some(dynamic.snapshot_boundary().clone());
                }
                snapshot_bytes = ctx.snapshot_bytes.clone();
            }
            _ => {}
        }

        frames.push(ScopedWireFrame {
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
    pub(super) replica: ReplicaState,
    pub(super) payloads: BTreeMap<String, Vec<u8>>,
    pub(super) snapshot_bytes: Option<Vec<u8>>,
}

/// Recover a registered group's [`ReplicaState`] from its isolated Redb namespace,
/// reconstructing `DynamicMembershipState` deterministically from `SnapshotConfigBoundary`
/// plus every retained suffix [`ConfigLogEntry`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub(super) fn apply_loaded_group_state(
    mut replica: ReplicaState,
    loaded: LoadedGroupState,
    initial_config: Option<&MembershipConfig>,
    min_safe_voters: usize,
    identity: &MoltenRaftIdentity,
) -> Result<RecoveredGroupRuntime, MultiRaftRuntimeError> {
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
                    MultiRaftRuntimeError::InvalidGroupConfig(
                        "dynamic recovery requires initial or snapshot config boundary".to_owned(),
                    )
                })?;
                SnapshotConfigBoundary {
                    last_included_index: 0,
                    last_included_term: 0,
                    config: init_cfg,
                }
            }
        };
        let reconstructed = DynamicMembershipState::reconstruct(
            boundary,
            loaded.config_entries,
            replica.commit_index,
            min_safe_voters,
        )?;
        replica.membership = reconstructed.active_config().to_static_membership();
        replica.member_role = reconstructed.role_of(&replica.node_id).unwrap_or(MemberRole::Learner);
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
        .election_timer_ref(&ElectionTimer {
            group_binding_ref: &replica.profile.group_binding_ref,
            node_id: &replica.node_id,
            service_generation: replica.profile.service_generation,
            term: replica.current_term,
            sequence: replica.election_timer_sequence,
        })
        .map_err(|err| RuntimeError::Storage(format!("recovered timer ref: {err:?}")))?;

    if let Some(cause) = hard.rebuild_cause {
        let round_ref = labeled_ref("multiraft-rebuild", &format!("{}-{}", replica.node_id, replica.current_term));
        replica = begin_rebuild(&replica, cause.into(), round_ref, identity)?;
    } else {
        validate_recovered_replica_state(&replica, identity)?;
    }

    Ok(RecoveredGroupRuntime {
        replica,
        payloads: loaded.payloads,
        snapshot_bytes,
    })
}

fn build_hard_state(state: &ReplicaState) -> PersistedHardState {
    let rebuild_cause = match &state.rejoin {
        ReplicaRejoin::Rebuilding(rebuild) => Some(PersistedRebuildCause::from(rebuild.cause)),
        ReplicaRejoin::VoteFenced { .. } => Some(PersistedRebuildCause::Detected),
        ReplicaRejoin::Voter | ReplicaRejoin::Recovering(_) => None,
    };
    PersistedHardState {
        current_term: state.current_term,
        voted_for: state.voted_for.clone(),
        commit_index: state.commit_index,
        last_applied: state.last_applied,
        highest_fencing_token: 0,
        recovery_required: matches!(state.rejoin, ReplicaRejoin::Recovering(_)),
        rebuild_cause,
        seeded: true,
        is_bootstrap_seed: false,
        applied_commits: 0,
        term_start_index: None,
        term_start_entry_ref: None,
        term_fencing_token: None,
    }
}
