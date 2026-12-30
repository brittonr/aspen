//! Startup profile/membership validation and Redb metadata/hard-state recovery for
//! [`crate::member::RaftNode`].

use molten_raft_core::identity::ReplicaIdentity as _;

use crate::member::RaftStateMachine;

pub(in crate::member) struct RecoveredStartupState {
    pub(in crate::member) voter_list: Vec<String>,
    pub(in crate::member) command_schema_ref: String,
    pub(in crate::member) identity: crate::naming::MoltenRaftIdentity,
    pub(in crate::member) replica: molten_raft_core::model::ReplicaState,
    pub(in crate::member) store: crate::storage::RedbRaftStore,
    pub(in crate::member) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(in crate::member) has_genesis_seed: bool,
    pub(in crate::member) seeded: bool,
    pub(in crate::member) is_bootstrap_seed: bool,
    pub(in crate::member) needs_genesis_snapshot: bool,
    pub(in crate::member) term_fence: Option<crate::member::TermFence>,
    pub(in crate::member) highest_fencing_token: u64,
    pub(in crate::member) applied_commits: u64,
}

pub(in crate::member) fn recover_startup_state(
    config: &crate::member::RaftNodeConfig,
    state_machine: &std::sync::Arc<dyn RaftStateMachine>,
) -> Result<RecoveredStartupState, crate::member::RuntimeError> {
    let mut all_voters: std::collections::BTreeSet<String> = config.peers.keys().cloned().collect();
    all_voters.insert(config.node_id.clone());
    let voter_list: Vec<String> = all_voters.into_iter().collect();
    let voter_count = match voter_list.len() {
        3 => molten_raft_core::model::StaticVoterCount::Three,
        5 => molten_raft_core::model::StaticVoterCount::Five,
        other => {
            return Err(crate::member::RuntimeError::Config(format!(
                "molten-raft-core requires 3 or 5 voters, got {other}"
            )));
        }
    };

    if let Some(pref) = &config.preferred_leader
        && !voter_list.contains(pref)
    {
        return Err(crate::member::RuntimeError::Config(format!("preferred_leader '{pref}' is not in voter set")));
    }

    let group_binding_ref = crate::naming::labeled_ref("molten-raft-group", &config.group_name);
    let membership_ref = crate::naming::labeled_ref("molten-raft-membership", &voter_list.join(","));
    let command_schema_ref = crate::naming::labeled_ref("molten-raft-command-schema", &config.command_schema);

    let profile = molten_raft_core::model::ReplicaProfile {
        profile_ref: crate::naming::labeled_ref("profile", &config.group_name),
        group_binding_ref,
        service_generation: crate::member::SERVICE_GENERATION,
        protocol_ref: crate::naming::labeled_ref("protocol", "molten-raft-runtime-v1"),
        durable_log_ref: crate::naming::labeled_ref("durable-log", &config.node_id),
        snapshot_store_ref: crate::naming::labeled_ref("snapshot-store", &config.node_id),
        timer_profile_ref: crate::naming::labeled_ref("timer", &config.group_name),
        entropy_profile_ref: crate::naming::labeled_ref("entropy", &config.node_id),
        placement_ref: crate::naming::labeled_ref("placement", &config.node_id),
        fencing_ref: crate::naming::labeled_ref("fencing", &config.group_name),
        supervision_ref: crate::naming::labeled_ref("supervision", &config.group_name),
        resource_profile_ref: crate::naming::labeled_ref("resource", &config.group_name),
        fencing_epoch: crate::member::FENCING_EPOCH,
        heartbeat_ticks: crate::member::HEARTBEAT_TICKS,
        election_min_ticks: crate::member::ELECTION_MIN_TICKS,
        election_max_ticks: crate::member::ELECTION_MAX_TICKS,
        max_log_entries: molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES,
        snapshot_threshold_entries: config
            .snapshot_threshold
            .clamp(1, molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES.saturating_sub(1)),
        request_retention_entries: crate::member::REQUEST_RETENTION,
        max_message_entries: molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES,
        max_effects_per_step: crate::member::EFFECT_LIMIT,
    };
    molten_raft_core::admission::validate_profile(&profile, voter_count)
        .map_err(|err| crate::member::RuntimeError::Config(format!("invalid profile: {err:?}")))?;

    let binding = molten_raft_core::admission::MembershipBinding {
        membership_ref: &membership_ref,
        config_epoch: crate::member::CONFIG_EPOCH,
        voter_count,
    };
    let membership = molten_raft_core::admission::validate_membership(
        &config.node_id,
        molten_raft_core::model::StaticMembership {
            membership_ref: membership_ref.clone(),
            config_epoch: crate::member::CONFIG_EPOCH,
            voters: voter_list.clone(),
        },
        &binding,
    )
    .map_err(|err| crate::member::RuntimeError::Config(format!("invalid membership: {err:?}")))?;

    let store = match &config.state_dir {
        Some(dir) => crate::storage::RedbRaftStore::open(dir)?,
        None => crate::storage::RedbRaftStore::in_memory()?,
    };
    let loaded = store.load_metadata()?;
    let identity = crate::naming::MoltenRaftIdentity;

    let mut replica =
        molten_raft_core::admission::initial_state(config.node_id.clone(), membership, profile, &identity)
            .map_err(|err| crate::member::RuntimeError::Config(format!("init replica state: {err:?}")))?;

    let payloads = loaded.payloads;
    let has_genesis_seed = loaded.has_genesis_seed;
    let mut highest_fencing_token: u64 = 0;
    let mut applied_commits: u64 = 0;
    let mut term_fence: Option<crate::member::TermFence> = None;

    let (initial_seeded, is_bootstrap_seed) = match config.bootstrap_mode {
        crate::member::BootstrapMode::Immediate => (true, false),
        crate::member::BootstrapMode::GenesisSeed { is_seed } => (is_seed, is_seed),
    };
    let mut is_seeded = initial_seeded;
    let mut has_bootstrap_seed = is_bootstrap_seed;
    let mut needs_genesis_snapshot = is_bootstrap_seed;

    if let Some(hard) = loaded.hard_state {
        replica.current_term = hard.current_term;
        replica.voted_for = hard.voted_for;
        replica.commit_index = hard.commit_index;
        replica.last_applied = hard.last_applied;
        highest_fencing_token = hard.highest_fencing_token;
        applied_commits = hard.applied_commits;
        replica.log = loaded.log;
        if let Some(snap) = loaded.snapshot {
            replica.snapshot = Some(snap);
        }
        is_seeded = match config.bootstrap_mode {
            crate::member::BootstrapMode::Immediate => true,
            crate::member::BootstrapMode::GenesisSeed { is_seed } => {
                hard.seeded || is_seed || replica.snapshot.is_some() || has_genesis_seed
            }
        };
        has_bootstrap_seed = hard.is_bootstrap_seed || is_bootstrap_seed;
        needs_genesis_snapshot = has_bootstrap_seed && replica.snapshot.is_none() && !has_genesis_seed;
        if let (Some(start_index), Some(entry_ref), Some(token)) =
            (hard.term_start_index, hard.term_start_entry_ref, hard.term_fencing_token)
        {
            term_fence = Some(crate::member::TermFence {
                term: replica.current_term,
                term_start_index: start_index,
                token,
                commit_receipt_ref: entry_ref,
            });
        }
        // Advance last_applied to commit_index before rebuilding completed_requests so
        // any crash-window committed-but-unapplied entries are replayed synchronously below.
        replica.last_applied = replica.last_applied.max(replica.commit_index);
        // Rebuild bounded idempotency window from recovered snapshot + applied log suffix.
        let window_floor =
            replica.last_applied.saturating_sub(replica.profile.request_retention_entries).saturating_add(1);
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
        // Refresh active election timer ref for recovered term/sequence.
        replica.active_election_timer_ref = identity
            .election_timer_ref(&molten_raft_core::identity::ElectionTimer {
                group_binding_ref: &replica.profile.group_binding_ref,
                node_id: &replica.node_id,
                service_generation: replica.profile.service_generation,
                term: replica.current_term,
                sequence: replica.election_timer_sequence,
            })
            .map_err(|err| crate::member::RuntimeError::Storage(format!("timer ref: {err:?}")))?;
        if let Some(cause) = hard.rebuild_cause {
            let round_ref =
                crate::naming::labeled_ref("rebuild", &format!("{}-{}", config.node_id, replica.current_term));
            replica = molten_raft_core::transition::begin_rebuild(&replica, cause.into(), round_ref, &identity)
                .map_err(|err| crate::member::RuntimeError::Storage(format!("resume rebuild: {err:?}")))?;
        } else {
            molten_raft_core::transition::validate_recovered_replica_state(&replica, &identity)
                .map_err(|err| crate::member::RuntimeError::Storage(format!("validate recovered state: {err:?}")))?;
        }
    } else if config.rebuild_on_empty {
        let round_ref = crate::naming::labeled_ref("rebuild-empty", &config.node_id);
        replica = molten_raft_core::transition::begin_rebuild(
            &replica,
            molten_raft_core::model::RebuildCause::EmptyStart,
            round_ref,
            &identity,
        )
        .map_err(|err| crate::member::RuntimeError::Storage(format!("begin empty rebuild: {err:?}")))?;
    }

    super::apply::replay_recovered_state_machine(
        &super::apply::StateMachineRestoreInput {
            identity: &identity,
            replica: &replica,
            store: &store,
            payloads: &payloads,
            state_machine,
        },
        &mut term_fence,
        &mut highest_fencing_token,
    )?;

    Ok(RecoveredStartupState {
        voter_list,
        command_schema_ref,
        identity,
        replica,
        store,
        payloads,
        has_genesis_seed,
        seeded: is_seeded,
        is_bootstrap_seed: has_bootstrap_seed,
        needs_genesis_snapshot,
        term_fence,
        highest_fencing_token,
        applied_commits,
    })
}
