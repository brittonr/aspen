//! Types and constants for Raft §4.1 dynamic single-server membership reconfiguration.

use alloc::collections::BTreeSet;

use crate::model::majority_quorum;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical cluster member identifier.
pub type NodeId = String;

/// Minimum absolute voting cohort size required by Raft safety (at least one full voter).
pub const ABSOLUTE_MIN_VOTERS: usize = 1;
/// Default high-availability minimum safe voting cohort size (3 voting members, quorum = 2).
pub const DEFAULT_MIN_SAFE_VOTERS: usize = 3;
/// Hard upper bound on voting members in a single dynamic consensus group.
pub const MAX_DYNAMIC_VOTERS: usize = 9;

/// Single-server membership transition (Raft dissertation §4.1).
///
/// Every transition adds or removes at most one voting server, ensuring that any strict majority
/// of `C_old` and any strict majority of `C_new` always intersect in at least one server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConfigChange {
    /// Add a brand-new non-voting learner to catch up before voting promotion.
    AddLearner(NodeId),
    /// Promote an existing non-voting learner to a full voting member.
    PromoteVoter(NodeId),
    /// Demote an existing full voting member to a non-voting learner.
    DemoteToLearner(NodeId),
    /// Remove an existing member (voter, witness, or learner) from the group.
    RemoveMember(NodeId),
}

impl ConfigChange {
    /// The node identifier targeted by this configuration change.
    pub fn target_node(&self) -> &str {
        match self {
            Self::AddLearner(id) | Self::PromoteVoter(id) | Self::DemoteToLearner(id) | Self::RemoveMember(id) => {
                id.as_str()
            }
        }
    }

    /// Stable wire/log label for the configuration transition kind.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::AddLearner(_) => "add-learner",
            Self::PromoteVoter(_) => "promote-voter",
            Self::DemoteToLearner(_) => "demote-to-learner",
            Self::RemoveMember(_) => "remove-member",
        }
    }
}

/// An uncommitted configuration change currently appended to the Raft log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConfigChange {
    pub log_index: u64,
    pub term: u64,
    pub change: ConfigChange,
}

/// Snapshot of a membership configuration at a commit boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipSnapshot {
    pub config_epoch: u64,
    pub voters: BTreeSet<NodeId>,
    pub witnesses: BTreeSet<NodeId>,
    pub learners: BTreeSet<NodeId>,
}

impl MembershipSnapshot {
    pub fn voting_count(&self) -> usize {
        self.voters.len().saturating_add(self.witnesses.len())
    }

    pub fn quorum_count(&self) -> usize {
        majority_quorum(self.voting_count())
    }

    pub fn voting_members(&self) -> BTreeSet<NodeId> {
        self.voters.union(&self.witnesses).cloned().collect()
    }
}

/// Summary returned when a single-server configuration transition is accepted into the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipTransition {
    pub pending: PendingConfigChange,
    pub previous_epoch: u64,
    pub new_epoch: u64,
    pub previous_quorum: usize,
    pub new_quorum: usize,
    pub previous_voting_count: usize,
    pub new_voting_count: usize,
}
