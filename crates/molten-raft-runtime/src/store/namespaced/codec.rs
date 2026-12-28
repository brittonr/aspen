//! Serializable Redb mirror records for dynamic Multi-Raft configuration entries and snapshot
//! boundaries.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use std::collections::BTreeSet;

use molten_raft_core::reconfig::ConfigChange;
use molten_raft_core::reconfig::ConfigLogEntry;
use molten_raft_core::reconfig::MembershipConfig;
use molten_raft_core::reconfig::SnapshotConfigBoundary;
use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct StoredMembershipConfig {
    pub(crate) config_epoch: u64,
    pub(crate) config_ref: String,
    pub(crate) voters: BTreeSet<String>,
    pub(crate) witnesses: BTreeSet<String>,
    pub(crate) learners: BTreeSet<String>,
}

impl From<&MembershipConfig> for StoredMembershipConfig {
    fn from(cfg: &MembershipConfig) -> Self {
        Self {
            config_epoch: cfg.config_epoch,
            config_ref: cfg.config_ref.clone(),
            voters: cfg.voters.clone(),
            witnesses: cfg.witnesses.clone(),
            learners: cfg.learners.clone(),
        }
    }
}

impl From<StoredMembershipConfig> for MembershipConfig {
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum StoredConfigChange {
    AddLearner(String),
    PromoteVoter(String),
    RemoveVoter(String),
    DemoteToLearner(String),
    RemoveMember(String),
}

impl From<&ConfigChange> for StoredConfigChange {
    fn from(change: &ConfigChange) -> Self {
        match change {
            ConfigChange::AddLearner(id) => Self::AddLearner(id.clone()),
            ConfigChange::PromoteVoter(id) => Self::PromoteVoter(id.clone()),
            ConfigChange::RemoveVoter(id) => Self::RemoveVoter(id.clone()),
            ConfigChange::DemoteToLearner(id) => Self::DemoteToLearner(id.clone()),
            ConfigChange::RemoveMember(id) => Self::RemoveMember(id.clone()),
        }
    }
}

impl From<StoredConfigChange> for ConfigChange {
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct StoredConfigLogEntry {
    pub(crate) log_index: u64,
    pub(crate) term: u64,
    pub(crate) change: StoredConfigChange,
    pub(crate) config: StoredMembershipConfig,
}

impl From<&ConfigLogEntry> for StoredConfigLogEntry {
    fn from(entry: &ConfigLogEntry) -> Self {
        Self {
            log_index: entry.log_index,
            term: entry.term,
            change: StoredConfigChange::from(&entry.change),
            config: StoredMembershipConfig::from(&entry.config),
        }
    }
}

impl From<StoredConfigLogEntry> for ConfigLogEntry {
    fn from(entry: StoredConfigLogEntry) -> Self {
        Self {
            log_index: entry.log_index,
            term: entry.term,
            change: ConfigChange::from(entry.change),
            config: MembershipConfig::from(entry.config),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct StoredSnapshotConfigBoundary {
    pub(crate) last_included_index: u64,
    pub(crate) last_included_term: u64,
    pub(crate) config: StoredMembershipConfig,
}

impl From<&SnapshotConfigBoundary> for StoredSnapshotConfigBoundary {
    fn from(boundary: &SnapshotConfigBoundary) -> Self {
        Self {
            last_included_index: boundary.last_included_index,
            last_included_term: boundary.last_included_term,
            config: StoredMembershipConfig::from(&boundary.config),
        }
    }
}

impl From<StoredSnapshotConfigBoundary> for SnapshotConfigBoundary {
    fn from(boundary: StoredSnapshotConfigBoundary) -> Self {
        Self {
            last_included_index: boundary.last_included_index,
            last_included_term: boundary.last_included_term,
            config: MembershipConfig::from(boundary.config),
        }
    }
}
