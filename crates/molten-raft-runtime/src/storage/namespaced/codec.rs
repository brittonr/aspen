//! Serializable Redb mirror records for dynamic Multi-Raft configuration entries and snapshot
//! boundaries.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredMembershipConfig {
    pub(crate) config_epoch: u64,
    pub(crate) config_ref: String,
    pub(crate) voters: std::collections::BTreeSet<String>,
    pub(crate) witnesses: std::collections::BTreeSet<String>,
    pub(crate) learners: std::collections::BTreeSet<String>,
}

impl From<&molten_raft_core::reconfig::MembershipConfig> for StoredMembershipConfig {
    fn from(cfg: &molten_raft_core::reconfig::MembershipConfig) -> Self {
        Self {
            config_epoch: cfg.config_epoch,
            config_ref: cfg.config_ref.clone(),
            voters: cfg.voters.clone(),
            witnesses: cfg.witnesses.clone(),
            learners: cfg.learners.clone(),
        }
    }
}

impl From<StoredMembershipConfig> for molten_raft_core::reconfig::MembershipConfig {
    fn from(cfg: StoredMembershipConfig) -> Self {
        Self {
            config_epoch: cfg.config_epoch,
            config_ref: cfg.config_ref,
            voters: cfg.voters,
            witnesses: cfg.witnesses,
            learners: cfg.learners,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub(crate) enum StoredConfigChange {
    AddLearner(String),
    PromoteVoter(String),
    RemoveVoter(String),
    DemoteToLearner(String),
    RemoveMember(String),
}

impl From<&molten_raft_core::reconfig::ConfigChange> for StoredConfigChange {
    fn from(change: &molten_raft_core::reconfig::ConfigChange) -> Self {
        match change {
            molten_raft_core::reconfig::ConfigChange::AddLearner(id) => Self::AddLearner(id.clone()),
            molten_raft_core::reconfig::ConfigChange::PromoteVoter(id) => Self::PromoteVoter(id.clone()),
            molten_raft_core::reconfig::ConfigChange::RemoveVoter(id) => Self::RemoveVoter(id.clone()),
            molten_raft_core::reconfig::ConfigChange::DemoteToLearner(id) => Self::DemoteToLearner(id.clone()),
            molten_raft_core::reconfig::ConfigChange::RemoveMember(id) => Self::RemoveMember(id.clone()),
        }
    }
}

impl From<StoredConfigChange> for molten_raft_core::reconfig::ConfigChange {
    fn from(change: StoredConfigChange) -> Self {
        match change {
            StoredConfigChange::AddLearner(id) => Self::AddLearner(id),
            StoredConfigChange::PromoteVoter(id) => Self::PromoteVoter(id),
            StoredConfigChange::RemoveVoter(id) => Self::RemoveVoter(id),
            StoredConfigChange::DemoteToLearner(id) => Self::DemoteToLearner(id),
            StoredConfigChange::RemoveMember(id) => Self::RemoveMember(id),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredConfigLogEntry {
    pub(crate) log_index: u64,
    pub(crate) term: u64,
    pub(crate) change: StoredConfigChange,
    pub(crate) config: StoredMembershipConfig,
}

impl From<&molten_raft_core::reconfig::ConfigLogEntry> for StoredConfigLogEntry {
    fn from(entry: &molten_raft_core::reconfig::ConfigLogEntry) -> Self {
        Self {
            log_index: entry.log_index,
            term: entry.term,
            change: StoredConfigChange::from(&entry.change),
            config: StoredMembershipConfig::from(&entry.config),
        }
    }
}

impl From<StoredConfigLogEntry> for molten_raft_core::reconfig::ConfigLogEntry {
    fn from(entry: StoredConfigLogEntry) -> Self {
        Self {
            log_index: entry.log_index,
            term: entry.term,
            change: molten_raft_core::reconfig::ConfigChange::from(entry.change),
            config: molten_raft_core::reconfig::MembershipConfig::from(entry.config),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredSnapshotConfigBoundary {
    pub(crate) last_included_index: u64,
    pub(crate) last_included_term: u64,
    pub(crate) config: StoredMembershipConfig,
}

impl From<&molten_raft_core::reconfig::SnapshotConfigBoundary> for StoredSnapshotConfigBoundary {
    fn from(boundary: &molten_raft_core::reconfig::SnapshotConfigBoundary) -> Self {
        Self {
            last_included_index: boundary.last_included_index,
            last_included_term: boundary.last_included_term,
            config: StoredMembershipConfig::from(&boundary.config),
        }
    }
}

impl From<StoredSnapshotConfigBoundary> for molten_raft_core::reconfig::SnapshotConfigBoundary {
    fn from(boundary: StoredSnapshotConfigBoundary) -> Self {
        Self {
            last_included_index: boundary.last_included_index,
            last_included_term: boundary.last_included_term,
            config: molten_raft_core::reconfig::MembershipConfig::from(boundary.config),
        }
    }
}
