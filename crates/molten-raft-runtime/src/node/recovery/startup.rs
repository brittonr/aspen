//! Startup profile/membership validation and Redb metadata/hard-state recovery for
//! [`crate::node::RaftNode`].

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

use molten_raft_core::admission::MembershipBinding;
use molten_raft_core::admission::initial_state;
use molten_raft_core::admission::validate_membership;
use molten_raft_core::admission::validate_profile;
use molten_raft_core::identity::ReplicaIdentity as _;
use molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES;
use molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES;
use molten_raft_core::model::ReplicaProfile;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::model::StaticMembership;
use molten_raft_core::model::StaticVoterCount;
use molten_raft_core::transition::begin_rebuild;
use molten_raft_core::transition::validate_recovered_replica_state;

use super::replay::replay_recovered_state_machine;
use crate::identity::MoltenRaftIdentity;
use crate::identity::labeled_ref;
use crate::node::BootstrapMode;
use crate::node::CONFIG_EPOCH;
use crate::node::EFFECT_LIMIT;
use crate::node::ELECTION_MAX_TICKS;
use crate::node::ELECTION_MIN_TICKS;
use crate::node::FENCING_EPOCH;
use crate::node::HEARTBEAT_TICKS;
use crate::node::REQUEST_RETENTION;
use crate::node::RaftNodeConfig;
use crate::node::RaftStateMachine;
use crate::node::RuntimeError;
use crate::node::SERVICE_GENERATION;
use crate::node::TermFence;
use crate::store::RedbRaftStore;

pub(in crate::node) struct RecoveredStartupState {
    pub(in crate::node) voter_list: Vec<String>,
    pub(in crate::node) command_schema_ref: String,
    pub(in crate::node) identity: MoltenRaftIdentity,
    pub(in crate::node) replica: ReplicaState,
    pub(in crate::node) store: RedbRaftStore,
    pub(in crate::node) payloads: BTreeMap<String, Vec<u8>>,
    pub(in crate::node) has_genesis_seed: bool,
    pub(in crate::node) seeded: bool,
    pub(in crate::node) is_bootstrap_seed: bool,
    pub(in crate::node) needs_genesis_snapshot: bool,
    pub(in crate::node) term_fence: Option<TermFence>,
    pub(in crate::node) highest_fencing_token: u64,
    pub(in crate::node) applied_commits: u64,
}

pub(in crate::node) fn recover_startup_state(
    config: &RaftNodeConfig,
    state_machine: &Arc<dyn RaftStateMachine>,
) -> Result<RecoveredStartupState, RuntimeError> {
    let mut all_voters: BTreeSet<String> = config.peers.keys().cloned().collect();
    all_voters.insert(config.node_id.clone());
    let voter_list: Vec<String> = all_voters.into_iter().collect();
    let voter_count = match voter_list.len() {
        3 => StaticVoterCount::Three,
        5 => StaticVoterCount::Five,
        other => {
            return Err(RuntimeError::Config(format!("molten-raft-core requires 3 or 5 voters, got {other}")));
        }
    };

    if let Some(pref) = &config.preferred_leader
        && !voter_list.contains(pref)
    {
        return Err(RuntimeError::Config(format!("preferred_leader '{pref}' is not in voter set")));
    }

    let group_binding_ref = labeled_ref("molten-raft-group", &config.group_name);
    let membership_ref = labeled_ref("molten-raft-membership", &voter_list.join(","));
    let command_schema_ref = labeled_ref("molten-raft-command-schema", &config.command_schema);

    let profile = ReplicaProfile {
        profile_ref: labeled_ref("profile", &config.group_name),
        group_binding_ref,
        service_generation: SERVICE_GENERATION,
        protocol_ref: labeled_ref("protocol", "molten-raft-runtime-v1"),
        durable_log_ref: labeled_ref("durable-log", &config.node_id),
        snapshot_store_ref: labeled_ref("snapshot-store", &config.node_id),
        timer_profile_ref: labeled_ref("timer", &config.group_name),
        entropy_profile_ref: labeled_ref("entropy", &config.node_id),
        placement_ref: labeled_ref("placement", &config.node_id),
        fencing_ref: labeled_ref("fencing", &config.group_name),
        supervision_ref: labeled_ref("supervision", &config.group_name),
        resource_profile_ref: labeled_ref("resource", &config.group_name),
        fencing_epoch: FENCING_EPOCH,
        heartbeat_ticks: HEARTBEAT_TICKS,
        election_min_ticks: ELECTION_MIN_TICKS,
        election_max_ticks: ELECTION_MAX_TICKS,
        max_log_entries: MAX_REPLICA_LOG_ENTRIES,
        snapshot_threshold_entries: config.snapshot_threshold.clamp(1, MAX_REPLICA_LOG_ENTRIES.saturating_sub(1)),
        request_retention_entries: REQUEST_RETENTION,
        max_message_entries: MAX_REPLICA_MESSAGE_ENTRIES,
        max_effects_per_step: EFFECT_LIMIT,
    };
    validate_profile(&profile, voter_count).map_err(|err| RuntimeError::Config(format!("invalid profile: {err:?}")))?;

    let binding = MembershipBinding {
        membership_ref: &membership_ref,
        config_epoch: CONFIG_EPOCH,
        voter_count,
    };
    let membership = validate_membership(
        &config.node_id,
        StaticMembership {
            membership_ref: membership_ref.clone(),
            config_epoch: CONFIG_EPOCH,
            voters: voter_list.clone(),
        },
        &binding,
    )
    .map_err(|err| RuntimeError::Config(format!("invalid membership: {err:?}")))?;

    let store = match &config.state_dir {
        Some(dir) => RedbRaftStore::open(dir)?,
        None => RedbRaftStore::in_memory()?,
    };
    let loaded = store.load_metadata()?;
    let identity = MoltenRaftIdentity;

    let mut replica = initial_state(config.node_id.clone(), membership, profile, &identity)
        .map_err(|err| RuntimeError::Config(format!("init replica state: {err:?}")))?;

    let payloads = loaded.payloads;
    let has_genesis_seed = loaded.has_genesis_seed;
    let mut highest_fencing_token: u64 = 0;
    let mut applied_commits: u64 = 0;
    let mut term_fence: Option<TermFence> = None;

    let (initial_seeded, is_bootstrap_seed) = match config.bootstrap_mode {
        BootstrapMode::Immediate => (true, false),
        BootstrapMode::GenesisSeed { is_seed } => (is_seed, is_seed),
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
            BootstrapMode::Immediate => true,
            BootstrapMode::GenesisSeed { is_seed } => {
                hard.seeded || is_seed || replica.snapshot.is_some() || has_genesis_seed
            }
        };
        has_bootstrap_seed = hard.is_bootstrap_seed || is_bootstrap_seed;
        needs_genesis_snapshot = has_bootstrap_seed && replica.snapshot.is_none() && !has_genesis_seed;
        if let (Some(start_index), Some(entry_ref), Some(token)) =
            (hard.term_start_index, hard.term_start_entry_ref, hard.term_fencing_token)
        {
            term_fence = Some(TermFence {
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
            .map_err(|err| RuntimeError::Storage(format!("timer ref: {err:?}")))?;
        if let Some(cause) = hard.rebuild_cause {
            let round_ref = labeled_ref("rebuild", &format!("{}-{}", config.node_id, replica.current_term));
            replica = begin_rebuild(&replica, cause.into(), round_ref, &identity)
                .map_err(|err| RuntimeError::Storage(format!("resume rebuild: {err:?}")))?;
        } else {
            validate_recovered_replica_state(&replica, &identity)
                .map_err(|err| RuntimeError::Storage(format!("validate recovered state: {err:?}")))?;
        }
    } else if config.rebuild_on_empty {
        let round_ref = labeled_ref("rebuild-empty", &config.node_id);
        replica = begin_rebuild(&replica, molten_raft_core::model::RebuildCause::EmptyStart, round_ref, &identity)
            .map_err(|err| RuntimeError::Storage(format!("begin empty rebuild: {err:?}")))?;
    }

    replay_recovered_state_machine(
        &super::replay::StateMachineRestoreInput {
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
