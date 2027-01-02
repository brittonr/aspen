//! The static Raft group the world runs: start admission through `molten-raft-core`, the durable
//! restart of one replica, and the command projection of a committed log.
//!
//! Every step's transition is applied with its effects at once, so a replica's durable Raft state
//! is its whole state minus the volatile leader, vote-tally, replication-progress and read fields;
//! a restart rebuilds the follower the shell's recovery would rebuild from those durable records.

use molten_raft_core::identity::ReplicaIdentity;

/// The service generation, configuration epoch, and fencing epoch of the one group.
pub(in super::super) const GROUP_EPOCH: u64 = 1;
const HEARTBEAT_TICKS: u64 = 2;
const ELECTION_MIN_TICKS: u64 = 4;
const ELECTION_MAX_TICKS: u64 = 8;
const EFFECTS_PER_STEP: usize = 64;
const RETAINED_REQUESTS: u64 = 2_048;

fn group_ref(label: &str) -> String {
    crate::fabric_simulation::blake3_ref(format!("fastpath-sim-group\n{label}").as_bytes())
}

fn profile() -> molten_raft_core::model::ReplicaProfile {
    molten_raft_core::model::ReplicaProfile {
        profile_ref: group_ref("profile"),
        group_binding_ref: group_ref("binding"),
        service_generation: GROUP_EPOCH,
        protocol_ref: group_ref("protocol"),
        durable_log_ref: group_ref("durable-log"),
        snapshot_store_ref: group_ref("snapshot-store"),
        timer_profile_ref: group_ref("timers"),
        entropy_profile_ref: group_ref("entropy"),
        placement_ref: group_ref("placement"),
        fencing_ref: group_ref("fencing"),
        fencing_epoch: GROUP_EPOCH,
        supervision_ref: group_ref("supervision"),
        resource_profile_ref: group_ref("resources"),
        heartbeat_ticks: HEARTBEAT_TICKS,
        election_min_ticks: ELECTION_MIN_TICKS,
        election_max_ticks: ELECTION_MAX_TICKS,
        max_log_entries: molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES,
        snapshot_threshold_entries: molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES / 2,
        request_retention_entries: RETAINED_REQUESTS,
        max_message_entries: molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES,
        max_effects_per_step: EFFECTS_PER_STEP,
    }
}

/// Admit and start every voter of a `voters`-voter group, in node-id order.
// r[impl molten.consensus.live_raft_static_voter_counts]
pub(in super::super) fn start_group(
    voters: molten_raft_core::model::StaticVoterCount,
    ids: &[String],
) -> crate::failures::Result<Vec<molten_raft_core::model::ReplicaState>> {
    let profile = profile();
    molten_raft_core::admission::validate_profile(&profile, voters).map_err(raft_failure)?;
    let membership = molten_raft_core::model::StaticMembership {
        membership_ref: group_ref("membership"),
        config_epoch: GROUP_EPOCH,
        voters: ids.to_vec(),
    };
    let binding = molten_raft_core::admission::MembershipBinding {
        membership_ref: &membership.membership_ref,
        config_epoch: GROUP_EPOCH,
        voter_count: voters,
    };
    debug_assert_eq!(usize::try_from(voters.voters()).ok(), Some(ids.len()));
    debug_assert_eq!(binding.config_epoch, GROUP_EPOCH);
    ids.iter()
        .map(|id| {
            let admitted = molten_raft_core::admission::validate_membership(id, membership.clone(), &binding)
                .map_err(raft_failure)?;
            molten_raft_core::admission::initial_state(
                id.clone(),
                admitted,
                profile.clone(),
                &crate::fabric_consistency::raft::CanonicalReplicaIdentity,
            )
            .map_err(raft_failure)
        })
        .collect()
}

fn raft_failure(error: molten_raft_core::denial::ReplicaError) -> crate::failures::Failure {
    crate::fabric_consistency::raft::replica_failure(error)
}

/// The follower a crashed replica restarts as: its durable term, vote, log, and commit index, with
/// a fresh election timer and no volatile leadership or replication state.
pub(in super::super) fn restarted(
    durable: &molten_raft_core::model::ReplicaState,
) -> crate::failures::Result<molten_raft_core::model::ReplicaState> {
    let mut state = durable.clone();
    state.role = molten_raft_core::model::ReplicaRole::Follower;
    state.lifecycle = molten_raft_core::model::ReplicaLifecycle::Running;
    state.leader_id = None;
    state.votes_received.clear();
    state.next_index.clear();
    state.match_index.clear();
    state.pending_reads.clear();
    state.quorum_confirmed_term = None;
    state.quorum_contact = None;
    state.is_leader_contact_fresh = false;
    state.pre_vote = None;
    state.last_applied = state.commit_index;
    state.election_timer_sequence = molten_raft_core::model::INITIAL_ELECTION_TIMER_SEQUENCE;
    state.active_election_timer_ref = crate::fabric_consistency::raft::CanonicalReplicaIdentity
        .election_timer_ref(&molten_raft_core::identity::ElectionTimer {
            group_binding_ref: &state.profile.group_binding_ref,
            node_id: &state.node_id,
            service_generation: state.profile.service_generation,
            term: state.current_term,
            sequence: state.election_timer_sequence,
        })
        .map_err(|error| crate::failures::Failure::Preserves(error.detail().to_owned()))?;
    molten_raft_core::transition::validate_recovered_replica_state(
        &state,
        &crate::fabric_consistency::raft::CanonicalReplicaIdentity,
    )
    .map_err(raft_failure)?;
    debug_assert_eq!(state.role, molten_raft_core::model::ReplicaRole::Follower);
    debug_assert_eq!(state.last_applied, state.commit_index);
    Ok(state)
}

/// What one committed Raft entry carries for the fast path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum EntryRole {
    /// Workload operation `index`.
    Command(usize),
    /// The recovery marker of view `view`.
    Marker { view: u64 },
    /// An election no-op, or anything else the fast path does not order.
    Other,
}

/// Classifies Raft entries by their schema and command content refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct EntryCatalog {
    command_schema: String,
    marker_schema: String,
    commands: std::collections::BTreeMap<String, usize>,
    markers: std::collections::BTreeMap<String, u64>,
}

impl EntryCatalog {
    pub(in super::super) fn new(command_refs: impl Iterator<Item = String>) -> Self {
        Self {
            command_schema: super::super::model::names::command_schema_ref(),
            marker_schema: super::super::model::names::marker_schema_ref(),
            commands: command_refs.enumerate().map(|(index, reference)| (reference, index)).collect(),
            markers: std::collections::BTreeMap::new(),
        }
    }

    pub(in super::super) fn command_schema(&self) -> &str {
        &self.command_schema
    }

    pub(in super::super) fn marker_schema(&self) -> &str {
        &self.marker_schema
    }

    /// Name the marker entry of `view`; a marker is registered before its entry is proposed.
    pub(in super::super) fn register_marker(&mut self, command_ref: String, view: u64) {
        self.markers.insert(command_ref, view);
    }

    pub(in super::super) fn role(&self, entry: &molten_raft_core::model::ReplicatedEntry) -> EntryRole {
        if entry.command_schema_ref == self.command_schema {
            return self.commands.get(&entry.command_ref).map_or(EntryRole::Other, |index| EntryRole::Command(*index));
        }
        if entry.command_schema_ref == self.marker_schema {
            return self
                .markers
                .get(&entry.command_ref)
                .map_or(EntryRole::Other, |view| EntryRole::Marker { view: *view });
        }
        EntryRole::Other
    }

    /// The committed entries of `state` with their roles, in log order.
    pub(in super::super) fn committed<'a>(
        &'a self,
        state: &'a molten_raft_core::model::ReplicaState,
    ) -> impl Iterator<Item = (&'a molten_raft_core::model::ReplicatedEntry, EntryRole)> + 'a {
        state
            .log
            .iter()
            .filter(|entry| entry.index <= state.commit_index)
            .map(|entry| (entry, self.role(entry)))
    }

    /// The workload operations of `state`'s committed log by command position.
    pub(in super::super) fn command_projection(&self, state: &molten_raft_core::model::ReplicaState) -> Vec<usize> {
        self.committed(state)
            .filter_map(|(_, role)| match role {
                EntryRole::Command(index) => Some(index),
                EntryRole::Marker { .. } | EntryRole::Other => None,
            })
            .collect()
    }
}
