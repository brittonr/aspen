//! Startup profile/membership validation and Redb metadata/hard-state recovery for
//! [`crate::member::ConsensusNode`].

use molten_raft_core::identity::ReplicaIdentity as _;

use crate::member::RaftStateMachine;

pub(in crate::member) struct RecoveredStartupState {
    pub(in crate::member) voter_list: Vec<String>,
    pub(in crate::member) command_schema_ref: String,
    pub(in crate::member) identity: crate::naming::ClusterNodeIdentity,
    pub(in crate::member) replica: molten_raft_core::model::ReplicaState,
    pub(in crate::member) store: crate::storage::RedbLogStore,
    pub(in crate::member) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(in crate::member) has_genesis_seed: bool,
    pub(in crate::member) seeded: bool,
    pub(in crate::member) is_bootstrap_seed: bool,
    pub(in crate::member) needs_genesis_snapshot: bool,
    pub(in crate::member) term_fence: Option<crate::member::TermFence>,
    pub(in crate::member) highest_fencing_token: u64,
    pub(in crate::member) applied_commits: u64,
}

fn build_validated_profile_and_membership(
    config: &crate::member::ConsensusNodeConfig,
) -> Result<
    (
        Vec<String>,
        String,
        molten_raft_core::model::ReplicaProfile,
        molten_raft_core::model::StaticMembership,
    ),
    crate::member::NodeError,
> {
    let mut all_voters: std::collections::BTreeSet<String> = config.peers.keys().cloned().collect();
    all_voters.insert(config.node_id.clone());
    let voter_list: Vec<String> = all_voters.into_iter().collect();
    let voter_count = match voter_list.len() {
        3 => molten_raft_core::model::StaticVoterCount::Three,
        5 => molten_raft_core::model::StaticVoterCount::Five,
        other => {
            return Err(crate::member::NodeError::Config(format!(
                "molten-raft-core requires 3 or 5 voters, got {other}"
            )));
        }
    };
    if let Some(pref) = &config.preferred_leader
        && !voter_list.contains(pref)
    {
        return Err(crate::member::NodeError::Config(format!("preferred_leader '{pref}' is not in voter set")));
    }

    let label = |domain, value: &str| crate::naming::labeled_ref(crate::naming::RefDomain(domain), value);
    let group_binding_ref = label("molten-raft-group", &config.group_name);
    let membership_ref = label("molten-raft-membership", &voter_list.join(","));
    let command_schema_ref = label("molten-raft-command-schema", &config.command_schema);

    let profile = molten_raft_core::model::ReplicaProfile {
        profile_ref: label("profile", &config.group_name),
        group_binding_ref,
        service_generation: crate::member::SERVICE_GENERATION,
        protocol_ref: label("protocol", "molten-raft-runtime-v1"),
        durable_log_ref: label("durable-log", &config.node_id),
        snapshot_store_ref: label("snapshot-store", &config.node_id),
        timer_profile_ref: label("timer", &config.group_name),
        entropy_profile_ref: label("entropy", &config.node_id),
        placement_ref: label("placement", &config.node_id),
        fencing_ref: label("fencing", &config.group_name),
        supervision_ref: label("supervision", &config.group_name),
        resource_profile_ref: label("resource", &config.group_name),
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
        .map_err(|err| crate::member::NodeError::Config(format!("invalid profile: {err:?}")))?;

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
    .map_err(|err| crate::member::NodeError::Config(format!("invalid membership: {err:?}")))?;
    debug_assert!(voter_list.contains(&config.node_id));
    debug_assert_eq!(membership.voters, voter_list);
    Ok((voter_list, command_schema_ref, profile, membership))
}

struct RecoveredHardStateFlags {
    is_seeded: bool,
    has_bootstrap_seed: bool,
    needs_genesis_snapshot: bool,
    term_fence: Option<crate::member::TermFence>,
    highest_fencing_token: u64,
    applied_commits: u64,
}

fn populate_hard_state_fields(
    config: &crate::member::ConsensusNodeConfig,
    replica: &mut molten_raft_core::model::ReplicaState,
    loaded: crate::storage::LoadedStoreMetadata,
    hard: crate::storage::PersistedHardState,
) -> RecoveredHardStateFlags {
    let is_bootstrap_seed =
        matches!(config.bootstrap_mode, crate::member::BootstrapMode::GenesisSeed { is_seed: true });
    replica.current_term = hard.current_term;
    replica.voted_for = hard.voted_for;
    replica.commit_index = hard.commit_index;
    replica.last_applied = hard.last_applied.max(hard.commit_index);
    replica.log = loaded.log;
    if let Some(snap) = loaded.snapshot {
        replica.snapshot = Some(snap);
    }
    let is_seeded = match config.bootstrap_mode {
        crate::member::BootstrapMode::Immediate => true,
        crate::member::BootstrapMode::GenesisSeed { is_seed } => {
            hard.seeded || is_seed || replica.snapshot.is_some() || loaded.has_genesis_seed
        }
    };
    let has_bootstrap_seed = hard.is_bootstrap_seed || is_bootstrap_seed;
    let needs_genesis_snapshot = has_bootstrap_seed && replica.snapshot.is_none() && !loaded.has_genesis_seed;
    let term_fence = match (hard.term_start_index, hard.term_start_entry_ref, hard.term_fencing_token) {
        (Some(start_index), Some(entry_ref), Some(token)) => Some(crate::member::TermFence {
            term: replica.current_term,
            term_start_index: start_index,
            token,
            commit_receipt_ref: entry_ref,
        }),
        _ => None,
    };
    debug_assert!(replica.last_applied >= replica.commit_index);
    debug_assert!(term_fence.as_ref().is_none_or(|f| f.term == replica.current_term));
    RecoveredHardStateFlags {
        is_seeded,
        has_bootstrap_seed,
        needs_genesis_snapshot,
        term_fence,
        highest_fencing_token: hard.highest_fencing_token,
        applied_commits: hard.applied_commits,
    }
}

fn hydrate_replica_from_hard_state(
    config: &crate::member::ConsensusNodeConfig,
    identity: &crate::naming::ClusterNodeIdentity,
    replica: &mut molten_raft_core::model::ReplicaState,
    mut loaded: crate::storage::LoadedStoreMetadata,
) -> Result<RecoveredHardStateFlags, crate::member::NodeError> {
    if let Some(hard) = loaded.hard_state.take() {
        let rebuild_cause = hard.rebuild_cause;
        let flags = populate_hard_state_fields(config, replica, loaded, hard);
        rebuild_completed_requests_and_timer(replica, identity)?;
        if let Some(cause) = rebuild_cause {
            let round_ref = crate::naming::labeled_ref(
                crate::naming::RefDomain("rebuild"),
                &format!("{}-{}", config.node_id, replica.current_term),
            );
            *replica = molten_raft_core::transition::begin_rebuild(replica, cause.into(), round_ref, identity)
                .map_err(|err| crate::member::NodeError::Storage(format!("resume rebuild: {err:?}")))?;
        } else {
            molten_raft_core::transition::validate_recovered_replica_state(replica, identity)
                .map_err(|err| crate::member::NodeError::Storage(format!("validate recovered state: {err:?}")))?;
        }
        debug_assert!(!replica.active_election_timer_ref.is_empty());
        return Ok(flags);
    }

    let (is_seeded, has_bootstrap_seed) = match config.bootstrap_mode {
        crate::member::BootstrapMode::Immediate => (true, false),
        crate::member::BootstrapMode::GenesisSeed { is_seed } => (is_seed, is_seed),
    };
    if config.rebuild_on_empty {
        let round_ref = crate::naming::labeled_ref(crate::naming::RefDomain("rebuild-empty"), &config.node_id);
        *replica = molten_raft_core::transition::begin_rebuild(
            replica,
            molten_raft_core::model::RebuildCause::EmptyStart,
            round_ref,
            identity,
        )
        .map_err(|err| crate::member::NodeError::Storage(format!("begin empty rebuild: {err:?}")))?;
    }
    debug_assert!(!has_bootstrap_seed || is_seeded);
    Ok(RecoveredHardStateFlags {
        is_seeded,
        has_bootstrap_seed,
        needs_genesis_snapshot: has_bootstrap_seed,
        term_fence: None,
        highest_fencing_token: 0,
        applied_commits: 0,
    })
}

fn rebuild_completed_requests_and_timer(
    replica: &mut molten_raft_core::model::ReplicaState,
    identity: &crate::naming::ClusterNodeIdentity,
) -> Result<(), crate::member::NodeError> {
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
        .map_err(|err| crate::member::NodeError::Storage(format!("timer ref: {err:?}")))?;
    debug_assert!(!replica.active_election_timer_ref.is_empty());
    debug_assert!(replica.completed_requests.values().all(|idx| *idx <= last_applied));
    Ok(())
}

pub(in crate::member) fn recover_startup_state(
    config: &crate::member::ConsensusNodeConfig,
    state_machine: &std::sync::Arc<dyn RaftStateMachine>,
) -> Result<RecoveredStartupState, crate::member::NodeError> {
    let (voter_list, command_schema_ref, profile, membership) = build_validated_profile_and_membership(config)?;
    let store = match &config.state_dir {
        Some(dir) => crate::storage::RedbLogStore::open(dir)?,
        None => crate::storage::RedbLogStore::in_memory()?,
    };
    let mut loaded = store.load_metadata()?;
    let payloads = std::mem::take(&mut loaded.payloads);
    let has_genesis_seed = loaded.has_genesis_seed;
    let identity = crate::naming::ClusterNodeIdentity;

    let mut replica =
        molten_raft_core::admission::initial_state(config.node_id.clone(), membership, profile, &identity)
            .map_err(|err| crate::member::NodeError::Config(format!("init replica state: {err:?}")))?;
    let mut flags = hydrate_replica_from_hard_state(config, &identity, &mut replica, loaded)?;

    super::apply::replay_recovered_state_machine(
        &super::apply::StateMachineRestoreInput {
            identity: &identity,
            replica: &replica,
            store: &store,
            payloads: &payloads,
            state_machine,
        },
        &mut flags.term_fence,
        &mut flags.highest_fencing_token,
    )?;

    debug_assert!(voter_list.contains(&config.node_id));
    debug_assert_eq!(replica.node_id, config.node_id);
    Ok(RecoveredStartupState {
        voter_list,
        command_schema_ref,
        identity,
        replica,
        store,
        payloads,
        has_genesis_seed,
        seeded: flags.is_seeded,
        is_bootstrap_seed: flags.has_bootstrap_seed,
        needs_genesis_snapshot: flags.needs_genesis_snapshot,
        term_fence: flags.term_fence,
        highest_fencing_token: flags.highest_fencing_token,
        applied_commits: flags.applied_commits,
    })
}
