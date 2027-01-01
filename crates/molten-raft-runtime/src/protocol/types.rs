//! Serializable serde wire representations for Raft entries, snapshots, messages, and frame
//! metadata bodies.

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct WireEntry {
    pub(super) index: u64,
    pub(super) term: u64,
    pub(super) request_ref: String,
    pub(super) command_ref: String,
    pub(super) command_schema_ref: String,
}

impl From<&molten_raft_core::model::ReplicatedEntry> for WireEntry {
    fn from(entry: &molten_raft_core::model::ReplicatedEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref.clone(),
            command_ref: entry.command_ref.clone(),
            command_schema_ref: entry.command_schema_ref.clone(),
        }
    }
}

impl From<WireEntry> for molten_raft_core::model::ReplicatedEntry {
    fn from(entry: WireEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref,
            command_ref: entry.command_ref,
            command_schema_ref: entry.command_schema_ref,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct WireSnapshot {
    pub(super) snapshot_ref: String,
    pub(super) group_binding_ref: String,
    pub(super) membership_ref: String,
    pub(super) config_epoch: u64,
    pub(super) fencing_epoch: u64,
    pub(super) last_included_index: u64,
    pub(super) last_included_term: u64,
    pub(super) application_state_ref: String,
    pub(super) completed_requests: std::collections::BTreeMap<String, u64>,
}

impl From<&molten_raft_core::model::ReplicaSnapshot> for WireSnapshot {
    fn from(snap: &molten_raft_core::model::ReplicaSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref.clone(),
            group_binding_ref: snap.group_binding_ref.clone(),
            membership_ref: snap.membership_ref.clone(),
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref.clone(),
            completed_requests: snap.completed_requests.clone(),
        }
    }
}

impl From<WireSnapshot> for molten_raft_core::model::ReplicaSnapshot {
    fn from(snap: WireSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref,
            group_binding_ref: snap.group_binding_ref,
            membership_ref: snap.membership_ref,
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref,
            completed_requests: snap.completed_requests,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub(super) enum WireMessage {
    RecoveryQuery {
        term: u64,
        requester_id: String,
        round_ref: String,
        from_index: u64,
        is_barrier: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RecoveryReport {
        term: u64,
        peer_id: String,
        round_ref: String,
        observation_ref: String,
        from_index: u64,
        last_log_index: u64,
        commit_index: u64,
        entries: Vec<WireEntry>,
        snapshot: Option<Box<WireSnapshot>>,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RequestVote {
        term: u64,
        candidate_id: String,
        last_log_index: u64,
        last_log_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    VoteResponse {
        term: u64,
        voter_id: String,
        granted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    PreVote {
        term: u64,
        candidate_id: String,
        round_ref: String,
        last_log_index: u64,
        last_log_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    PreVoteResponse {
        term: u64,
        voter_id: String,
        round_ref: String,
        granted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    AppendEntries {
        term: u64,
        leader_id: String,
        prev_log_index: u64,
        prev_log_term: u64,
        entries: Vec<WireEntry>,
        leader_commit: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    AppendResponse {
        term: u64,
        follower_id: String,
        success: bool,
        request_prev_log_index: u64,
        match_index: u64,
        conflict_index: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    ReadProbe {
        term: u64,
        leader_id: String,
        request_ref: String,
        required_index: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    ReadAcknowledgement {
        term: u64,
        follower_id: String,
        request_ref: String,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    InstallSnapshot {
        term: u64,
        leader_id: String,
        snapshot: Box<WireSnapshot>,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    SnapshotResponse {
        term: u64,
        follower_id: String,
        snapshot_index: u64,
        accepted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RebuildRequired {
        term: u64,
        leader_id: String,
        acknowledged_index: u64,
        acknowledged_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    TimeoutNow {
        term: u64,
        leader_id: String,
        config_epoch: u64,
        fencing_epoch: u64,
    },
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct WireGenesisSeedMeta {
    pub(super) snapshot_index: u64,
    pub(super) snapshot_term: u64,
    pub(super) application_state_ref: String,
    pub(super) byte_len: usize,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct WireFrameBody {
    pub(super) group_binding_ref: String,
    pub(super) service_generation: u64,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) message: WireMessage,
    pub(super) command_payloads: std::collections::BTreeMap<String, Vec<u8>>,
    #[serde(default = "default_none")]
    pub(super) snapshot_byte_len: Option<usize>,
    #[serde(default = "default_true")]
    pub(super) sender_seeded: bool,
    #[serde(default)]
    pub(super) bootstrap_seed: bool,
    #[serde(default = "default_none")]
    pub(super) genesis_seed: Option<WireGenesisSeedMeta>,
}

const fn default_none<T>() -> Option<T> {
    None
}

const fn default_true() -> bool {
    true
}
