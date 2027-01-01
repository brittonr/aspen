#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const COMMITTED_EPOCH_TOKEN_SCHEMA: &str = "molten.fabric.membership.committed-epoch-token.v1";

pub(super) const ACTOR_PLACEMENT_SCORE_DOMAIN: &str = "onixresearch.molten.fabric-membership.actor-owner-score.v1";

/// Strict separation between advisory liveness probes and Raft-committed authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum EpochAuthorityClass {
    AdvisoryUncommitted,
    RaftCommitted,
}

impl EpochAuthorityClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AdvisoryUncommitted => "advisory-uncommitted",
            Self::RaftCommitted => "raft-committed",
        }
    }

    pub const fn confers_placement_authority(self) -> bool {
        matches!(self, Self::RaftCommitted)
    }
}

/// Authentication status of an incoming liveness probe observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ProbeAuthStatus {
    Authenticated,
    Unauthenticated,
    Revoked,
}

/// Strictly advisory liveness observation; confers zero membership or placement authority.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdvisoryLivenessNotice {
    pub subject_node_id: String,
    pub reporter_node_id: String,
    pub class: super::super::FailureObservationClass,
    pub observed_at_ticks: u64,
    pub auth_status: ProbeAuthStatus,
    pub authority_class: EpochAuthorityClass,
}

/// Raft-committed authoritative `(membership_epoch, placement_epoch)` token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommittedEpochToken {
    pub schema: String,
    pub membership_epoch: u64,
    pub placement_epoch: u64,
    pub raft_term: u64,
    pub raft_log_index: u64,
    pub fencing_token: u64,
    pub commit_receipt_ref: String,
    pub active_nodes: Vec<String>,
    pub unavailable_nodes: Vec<String>,
}

/// Named previous/next epoch pair for validating monotonic Raft epoch advancement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommittedEpochAdvance<'a> {
    pub previous: &'a CommittedEpochToken,
    pub next: &'a CommittedEpochToken,
}

/// Input bundle for verifying that an actor owner and incarnation match the committed epoch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnerIncarnationCheck<'a> {
    pub token: &'a CommittedEpochToken,
    pub owner_node: &'a str,
    pub expected_placement_epoch: u64,
    pub expected_incarnation_id: u64,
    pub presented_placement_epoch: u64,
    pub presented_incarnation_id: u64,
}

/// Fail-closed issue returned by advisory-vs-committed epoch authority laws.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EpochAuthorityIssue {
    SchemaMismatch,
    UnauthenticatedProbe,
    RevokedProbeSender,
    UncommittedAdvisoryDenied,
    AdvisoryOverclaimsAuthority,
    ZeroEpochOrTerm,
    MalformedNodeId,
    MalformedCommitReceiptRef,
    MalformedActorKeyDigest,
    CollectionLimitExceeded,
    NodesNotStrictlyOrdered,
    NodeActiveAndUnavailable {
        node_id: String,
    },
    NonMonotonicMembershipEpoch {
        current: u64,
        presented: u64,
    },
    NonMonotonicPlacementEpoch {
        current: u64,
        presented: u64,
    },
    NonMonotonicFencingToken {
        current: u64,
        presented: u64,
    },
    NodeUnavailable {
        node_id: String,
    },
    NodeNotAdmitted {
        node_id: String,
    },
    NoHealthyTargetNode,
    StaleIncarnationFence {
        expected_epoch: u64,
        expected_incarnation: u64,
        actual_epoch: u64,
        actual_incarnation: u64,
    },
}
