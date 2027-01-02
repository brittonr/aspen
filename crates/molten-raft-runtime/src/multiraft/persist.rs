//! Per-group Redb effect persistence and outbound scoped frame packaging for
//! [`super::GroupClusterManager`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

#[path = "commit/recover.rs"]
pub(super) mod recover;

pub(super) struct GroupStorageContext {
    pub(super) store: crate::storage::GroupNamespaceStore,
    pub(super) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) snapshot_bytes: Option<Vec<u8>>,
    pub(super) command_schema_ref: String,
}

struct CollectedEffects {
    truncate_from: Option<u64>,
    entries: Vec<molten_raft_core::model::ReplicatedEntry>,
    snapshot_effect: Option<(molten_raft_core::model::ReplicaSnapshot, bool)>,
    needs_hard_state: bool,
}

fn collect_persistence_effects(effects: &[molten_raft_core::model::ReplicaEffect]) -> CollectedEffects {
    let total_entries: usize = effects
        .iter()
        .map(|effect| match effect {
            molten_raft_core::model::ReplicaEffect::PersistEntries { entries: batch, .. } => batch.len(),
            molten_raft_core::model::ReplicaEffect::PersistHardState { .. }
            | molten_raft_core::model::ReplicaEffect::PersistRebuildMarker { .. }
            | molten_raft_core::model::ReplicaEffect::FlushLog { .. }
            | molten_raft_core::model::ReplicaEffect::PersistCommit { .. }
            | molten_raft_core::model::ReplicaEffect::PersistSnapshot { .. }
            | molten_raft_core::model::ReplicaEffect::Send { .. }
            | molten_raft_core::model::ReplicaEffect::ArmElectionTimer { .. }
            | molten_raft_core::model::ReplicaEffect::ArmHeartbeatTimer
            | molten_raft_core::model::ReplicaEffect::RestoreApplicationSnapshot { .. }
            | molten_raft_core::model::ReplicaEffect::ApplyCommitted { .. }
            | molten_raft_core::model::ReplicaEffect::ProposalOutcome { .. }
            | molten_raft_core::model::ReplicaEffect::ReadOutcome { .. }
            | molten_raft_core::model::ReplicaEffect::LifecycleChanged { .. } => 0,
        })
        .sum();
    let mut truncate_from: Option<u64> = None;
    let mut entries = Vec::with_capacity(total_entries);
    let mut snapshot_effect = None;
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
            molten_raft_core::model::ReplicaEffect::FlushLog { .. }
            | molten_raft_core::model::ReplicaEffect::Send { .. }
            | molten_raft_core::model::ReplicaEffect::ArmElectionTimer { .. }
            | molten_raft_core::model::ReplicaEffect::ArmHeartbeatTimer
            | molten_raft_core::model::ReplicaEffect::RestoreApplicationSnapshot { .. }
            | molten_raft_core::model::ReplicaEffect::ApplyCommitted { .. }
            | molten_raft_core::model::ReplicaEffect::ProposalOutcome { .. }
            | molten_raft_core::model::ReplicaEffect::ReadOutcome { .. }
            | molten_raft_core::model::ReplicaEffect::LifecycleChanged { .. } => {}
        }
    }
    debug_assert_eq!(entries.len(), total_entries);
    debug_assert!(snapshot_effect.is_none() || needs_hard_state);
    CollectedEffects {
        truncate_from,
        entries,
        snapshot_effect,
        needs_hard_state,
    }
}

/// Persist all durability effects from one stepped group transition into its disjoint Redb
/// namespace before any outbound network frames are emitted.
pub(super) fn persist_step_effects(
    ctx: &mut GroupStorageContext,
    next_state: &molten_raft_core::model::ReplicaState,
    effects: &[molten_raft_core::model::ReplicaEffect],
    transient_snapshot_bytes: Option<&[u8]>,
) -> Result<(), super::types::GroupHostError> {
    let collected = collect_persistence_effects(effects);
    let has_log_writes = collected.truncate_from.is_some() || !collected.entries.is_empty();
    let has_state_writes = collected.snapshot_effect.is_some() || collected.needs_hard_state;
    if !has_log_writes && !has_state_writes {
        return Ok(());
    }
    debug_assert!(has_log_writes || has_state_writes);

    let mut config_entries = Vec::with_capacity(collected.entries.len());
    if let Some(dynamic) = next_state.dynamic_membership.as_ref() {
        for entry in &collected.entries {
            if let Some(cfg_entry) = dynamic.config_log().get(&entry.index) {
                config_entries.push(cfg_entry.clone());
            }
        }
    }

    let snapshot_boundary = next_state.dynamic_membership.as_ref().map(|dyn_mem| dyn_mem.snapshot_boundary());
    let snap_bytes_opt = transient_snapshot_bytes.or(ctx.snapshot_bytes.as_deref());
    let snapshot_tuple = match &collected.snapshot_effect {
        Some((snap, retain_suffix)) => {
            let bytes = snap_bytes_opt.ok_or_else(|| {
                crate::member::NodeError::Storage(format!(
                    "missing snapshot bytes for group {} at index {}",
                    ctx.store.table_namespace(),
                    snap.last_included_index
                ))
            })?;
            Some((snap, bytes, *retain_suffix, snapshot_boundary))
        }
        None => None,
    };

    let hard_state = collected.needs_hard_state.then(|| build_hard_state(next_state));
    let batch = crate::storage::GroupStepBatch {
        truncate_from: collected.truncate_from,
        entries: &collected.entries,
        payloads: &ctx.payloads,
        config_entries: &config_entries,
        snapshot: snapshot_tuple,
        hard_state: hard_state.as_ref(),
    };
    let _commits = ctx.store.persist_group_step(&batch)?;
    debug_assert!(collected.snapshot_effect.is_none() || snapshot_tuple.is_some());
    if let Some(bytes) = transient_snapshot_bytes
        && collected.snapshot_effect.is_some()
    {
        ctx.snapshot_bytes = Some(bytes.to_vec());
    }
    Ok(())
}

/// Package all `ReplicaEffect::Send` envelopes from a step into [`super::types::ScopedWireFrame`]s
/// carrying `(group_id, profile_id, generation)`, command payloads, and dynamic config metadata.
pub(super) fn collect_outbound_frames(
    routing_key: molten_raft_core::multiraft::GroupRoutingKey,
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
            molten_raft_core::model::Message::RecoveryQuery { .. }
            | molten_raft_core::model::Message::RequestVote { .. }
            | molten_raft_core::model::Message::VoteResponse { .. }
            | molten_raft_core::model::Message::PreVote { .. }
            | molten_raft_core::model::Message::PreVoteResponse { .. }
            | molten_raft_core::model::Message::AppendResponse { .. }
            | molten_raft_core::model::Message::ReadProbe { .. }
            | molten_raft_core::model::Message::ReadAcknowledgement { .. }
            | molten_raft_core::model::Message::SnapshotResponse { .. }
            | molten_raft_core::model::Message::RebuildRequired { .. }
            | molten_raft_core::model::Message::TimeoutNow { .. } => {}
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
    debug_assert!(frames.len() <= effects.len());
    debug_assert!(frames.iter().all(|f| f.routing_key == routing_key));
    frames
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
    debug_assert!(!state.node_id.is_empty());
    debug_assert_eq!(
        rebuild_cause.is_some(),
        matches!(
            state.rejoin,
            molten_raft_core::model::ReplicaRejoin::Rebuilding(_)
                | molten_raft_core::model::ReplicaRejoin::VoteFenced { .. }
        )
    );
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
