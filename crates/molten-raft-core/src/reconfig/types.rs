//! Types and constants for Raft §4.1 dynamic single-server membership reconfiguration
//! (`live-raft-dynamic-v1`).
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod constants {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    /// Canonical cluster member identifier.
    pub type NodeId = String;

    /// Minimum absolute voting cohort size required by Raft safety (at least one full voter).
    pub const ABSOLUTE_MIN_VOTERS: u32 = 1;
    /// Default high-availability minimum safe voting cohort size (3 voting members, quorum = 2).
    pub const DEFAULT_MIN_SAFE_VOTERS: u32 = 3;
    /// Hard upper bound on voting members in a single dynamic consensus group.
    pub const MAX_DYNAMIC_VOTERS: u32 = 9;
    /// Default initial canonical `config_ref` used by convenience constructors
    /// (`blake3("molten.raft.initial-dynamic-config-ref.v1")`).
    pub const INITIAL_DYNAMIC_CONFIG_REF: &str =
        "blake3:576eff5d93d31f20a4142b3771aa9f4adb446a3d540d9b0406b5954f030dc35f";
}

pub use self::constants::*;

/// Canonical identity port for deriving durable `config_ref` digests over [`MembershipConfig`].
pub trait MembershipConfigIdentity {
    /// Compute the canonical content ref (`blake3:<64 lowercase hex>`) for `config` over
    /// `(config_epoch, voters, witnesses, learners)`.
    fn membership_config_ref(&self, config: &MembershipConfig) -> Result<String, crate::denial::IdentityError>;
}

/// Single-server membership transition (Raft dissertation §4.1).
///
/// Every transition adds or removes at most one voting server, ensuring that any strict majority
/// of `C_old` and any strict majority of `C_new` always intersect in at least one server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ConfigChange {
    /// Add a brand-new non-voting learner to catch up before voting promotion.
    AddLearner(NodeId),
    /// Promote an existing caught-up non-voting learner to a full voting member.
    PromoteVoter(NodeId),
    /// Remove an existing voting member (full voter or witness) from the group.
    RemoveVoter(NodeId),
    /// Demote an existing full voting member to a non-voting learner.
    DemoteToLearner(NodeId),
    /// Remove an existing member (voter, witness, or learner) from the group.
    RemoveMember(NodeId),
}

impl ConfigChange {
    /// The node identifier targeted by this configuration change.
    pub fn target_node(&self) -> &str {
        match self {
            Self::AddLearner(id)
            | Self::PromoteVoter(id)
            | Self::RemoveVoter(id)
            | Self::DemoteToLearner(id)
            | Self::RemoveMember(id) => id.as_str(),
        }
    }

    /// Stable wire/log label for the configuration transition kind.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::AddLearner(_) => "add-learner",
            Self::PromoteVoter(_) => "promote-voter",
            Self::RemoveVoter(_) => "remove-voter",
            Self::DemoteToLearner(_) => "demote-to-learner",
            Self::RemoveMember(_) => "remove-member",
        }
    }

    /// Whether this transition removes its target from the voting cohort.
    pub const fn removes_voting_member(&self) -> bool {
        matches!(self, Self::RemoveVoter(_) | Self::DemoteToLearner(_) | Self::RemoveMember(_))
    }
}

/// Durable canonical membership configuration for `live-raft-dynamic-v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipConfig {
    pub config_epoch: u64,
    pub config_ref: String,
    pub voters: alloc::collections::BTreeSet<NodeId>,
    pub witnesses: alloc::collections::BTreeSet<NodeId>,
    pub learners: alloc::collections::BTreeSet<NodeId>,
}

impl MembershipConfig {
    /// Total voting members (`voters + witnesses`); learners never inflate quorum.
    pub fn voting_count(&self) -> u32 {
        crate::model::count_u32(&self.voters).saturating_add(crate::model::count_u32(&self.witnesses))
    }

    /// Strict-majority quorum over the voting cohort (`voters + witnesses`).
    pub fn quorum_count(&self) -> u32 {
        crate::model::majority_quorum_u32(self.voting_count())
    }

    /// Canonical sorted voting members (`voters` union `witnesses`).
    pub fn voting_members(&self) -> alloc::collections::BTreeSet<NodeId> {
        self.voters.union(&self.witnesses).cloned().collect()
    }

    /// Canonical sorted voting members as a vector.
    pub fn voting_members_vec(&self) -> Vec<NodeId> {
        self.voting_members().into_iter().collect()
    }

    /// Every known member (`voters` union `witnesses` union `learners`).
    pub fn all_members(&self) -> alloc::collections::BTreeSet<NodeId> {
        self.voters.union(&self.witnesses).cloned().chain(self.learners.iter().cloned()).collect()
    }

    /// Lookup a node's [`crate::model::MemberRole`] in this configuration.
    pub fn role_of(&self, node_id: &str) -> Option<crate::model::MemberRole> {
        if self.voters.contains(node_id) {
            Some(crate::model::MemberRole::Voter)
        } else if self.witnesses.contains(node_id) {
            Some(crate::model::MemberRole::Witness)
        } else if self.learners.contains(node_id) {
            Some(crate::model::MemberRole::Learner)
        } else {
            None
        }
    }

    /// Project the voting cohort into a [`crate::model::StaticMembership`] carrying `(config_epoch,
    /// config_ref)`.
    pub fn to_static_membership(&self) -> crate::model::StaticMembership {
        crate::model::StaticMembership {
            membership_ref: self.config_ref.clone(),
            config_epoch: self.config_epoch,
            voters: self.voting_members_vec(),
        }
    }

    /// Project into a [`crate::model::ClusterMemberConfig`].
    pub fn to_cluster_member_config(&self) -> crate::model::ClusterMemberConfig {
        crate::model::ClusterMemberConfig {
            membership_ref: self.config_ref.clone(),
            config_epoch: self.config_epoch,
            voters: self.voters.iter().cloned().collect(),
            witnesses: self.witnesses.iter().cloned().collect(),
            learners: self.learners.iter().cloned().collect(),
        }
    }

    /// Convert to a [`MembershipSnapshot`] at this boundary.
    pub fn to_snapshot(&self) -> MembershipSnapshot {
        MembershipSnapshot {
            config_epoch: self.config_epoch,
            config_ref: self.config_ref.clone(),
            voters: self.voters.clone(),
            witnesses: self.witnesses.clone(),
            learners: self.learners.clone(),
        }
    }
}

/// A durable configuration entry stored in the Raft log at `(log_index, term)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLogEntry {
    pub log_index: u64,
    pub term: u64,
    pub change: ConfigChange,
    pub config: MembershipConfig,
}

/// Configuration boundary persisted inside a Raft snapshot at `(last_included_index,
/// last_included_term)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotConfigBoundary {
    pub last_included_index: u64,
    pub last_included_term: u64,
    pub config: MembershipConfig,
}

/// An uncommitted configuration change currently appended to the Raft log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConfigChange {
    pub log_index: u64,
    pub term: u64,
    pub config_epoch: u64,
    pub config_ref: String,
    pub change: ConfigChange,
}

/// Snapshot of a membership configuration at a commit boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipSnapshot {
    pub config_epoch: u64,
    pub config_ref: String,
    pub voters: alloc::collections::BTreeSet<NodeId>,
    pub witnesses: alloc::collections::BTreeSet<NodeId>,
    pub learners: alloc::collections::BTreeSet<NodeId>,
}

impl MembershipSnapshot {
    pub fn voting_count(&self) -> u32 {
        crate::model::count_u32(&self.voters).saturating_add(crate::model::count_u32(&self.witnesses))
    }

    pub fn quorum_count(&self) -> u32 {
        crate::model::majority_quorum_u32(self.voting_count())
    }

    pub fn voting_members(&self) -> alloc::collections::BTreeSet<NodeId> {
        self.voters.union(&self.witnesses).cloned().collect()
    }

    pub fn to_membership_config(&self) -> MembershipConfig {
        MembershipConfig {
            config_epoch: self.config_epoch,
            config_ref: self.config_ref.clone(),
            voters: self.voters.clone(),
            witnesses: self.witnesses.clone(),
            learners: self.learners.clone(),
        }
    }
}

/// Summary returned when a single-server configuration transition is accepted into the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipTransition {
    pub pending: PendingConfigChange,
    pub previous_epoch: u64,
    pub new_epoch: u64,
    pub previous_config_ref: String,
    pub new_config_ref: String,
    pub previous_quorum: u32,
    pub new_quorum: u32,
    pub previous_voting_count: u32,
    pub new_voting_count: u32,
}
