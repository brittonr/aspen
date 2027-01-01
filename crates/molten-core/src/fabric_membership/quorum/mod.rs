//! Pure `#![no_std]` advisory-vs-committed epoch authority separation, generic
//! deterministic actor placement selection, and incarnation fencing laws.
//!
//! r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const COMMITTED_EPOCH_TOKEN_SCHEMA: &str = "molten.fabric.membership.committed-epoch-token.v1";

const ACTOR_PLACEMENT_SCORE_DOMAIN: &str = "onixresearch.molten.fabric-membership.actor-owner-score.v1";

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
    pub class: super::FailureObservationClass,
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

/// Validates an incoming advisory liveness notice without conferring placement authority.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn admit_advisory_liveness_notice(notice: &AdvisoryLivenessNotice) -> Result<(), EpochAuthorityIssue> {
    match notice.auth_status {
        ProbeAuthStatus::Unauthenticated => return Err(EpochAuthorityIssue::UnauthenticatedProbe),
        ProbeAuthStatus::Revoked => return Err(EpochAuthorityIssue::RevokedProbeSender),
        ProbeAuthStatus::Authenticated => {}
    }
    if notice.authority_class != EpochAuthorityClass::AdvisoryUncommitted {
        return Err(EpochAuthorityIssue::AdvisoryOverclaimsAuthority);
    }
    if !crate::fabric::valid_fabric_token(&notice.subject_node_id)
        || !crate::fabric::valid_fabric_token(&notice.reporter_node_id)
    {
        return Err(EpochAuthorityIssue::MalformedNodeId);
    }
    Ok(())
}

/// Enforces that only Raft-committed authority may confer membership or placement rights.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub const fn require_committed_placement_authority(class: EpochAuthorityClass) -> Result<(), EpochAuthorityIssue> {
    if class.confers_placement_authority() {
        Ok(())
    } else {
        Err(EpochAuthorityIssue::UncommittedAdvisoryDenied)
    }
}

/// Validates a Raft-committed `(membership_epoch, placement_epoch)` authority token.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn validate_committed_epoch_token(token: &CommittedEpochToken) -> Result<(), EpochAuthorityIssue> {
    if token.schema != COMMITTED_EPOCH_TOKEN_SCHEMA {
        return Err(EpochAuthorityIssue::SchemaMismatch);
    }
    let required_nonzero = [
        token.membership_epoch,
        token.placement_epoch,
        token.raft_term,
        token.raft_log_index,
        token.fencing_token,
    ];
    if required_nonzero.contains(&0) {
        return Err(EpochAuthorityIssue::ZeroEpochOrTerm);
    }
    if !crate::fabric::valid_blake3_ref(&token.commit_receipt_ref) {
        return Err(EpochAuthorityIssue::MalformedCommitReceiptRef);
    }
    if token.active_nodes.len() > super::MAX_MEMBERSHIP_ITEMS
        || token.unavailable_nodes.len() > super::MAX_MEMBERSHIP_ITEMS
    {
        return Err(EpochAuthorityIssue::CollectionLimitExceeded);
    }
    if !super::strictly_ordered_by(&token.active_nodes, String::as_str)
        || !super::strictly_ordered_by(&token.unavailable_nodes, String::as_str)
    {
        return Err(EpochAuthorityIssue::NodesNotStrictlyOrdered);
    }
    let mut active_set = alloc::collections::BTreeSet::new();
    for node in &token.active_nodes {
        if !crate::fabric::valid_fabric_token(node) {
            return Err(EpochAuthorityIssue::MalformedNodeId);
        }
        active_set.insert(node.as_str());
    }
    for node in &token.unavailable_nodes {
        if !crate::fabric::valid_fabric_token(node) {
            return Err(EpochAuthorityIssue::MalformedNodeId);
        }
        if active_set.contains(node.as_str()) {
            return Err(EpochAuthorityIssue::NodeActiveAndUnavailable { node_id: node.clone() });
        }
    }
    Ok(())
}

/// Validates monotonic progression between two Raft-committed epoch tokens.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn validate_committed_epoch_advance(advance: CommittedEpochAdvance<'_>) -> Result<(), EpochAuthorityIssue> {
    validate_committed_epoch_token(advance.previous)?;
    validate_committed_epoch_token(advance.next)?;
    if advance.next.membership_epoch < advance.previous.membership_epoch {
        return Err(EpochAuthorityIssue::NonMonotonicMembershipEpoch {
            current: advance.previous.membership_epoch,
            presented: advance.next.membership_epoch,
        });
    }
    if advance.next.placement_epoch <= advance.previous.placement_epoch {
        return Err(EpochAuthorityIssue::NonMonotonicPlacementEpoch {
            current: advance.previous.placement_epoch,
            presented: advance.next.placement_epoch,
        });
    }
    if advance.next.fencing_token <= advance.previous.fencing_token {
        return Err(EpochAuthorityIssue::NonMonotonicFencingToken {
            current: advance.previous.fencing_token,
            presented: advance.next.fencing_token,
        });
    }
    Ok(())
}

/// Deterministically selects a healthy owner node for any generic actor key digest using
/// rendezvous hashing over the Raft-committed `active_nodes` set.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn select_deterministic_actor_owner(
    token: &CommittedEpochToken,
    actor_key_digest: &str,
    excluded_nodes: &[&str],
) -> Result<String, EpochAuthorityIssue> {
    validate_committed_epoch_token(token)?;
    if !crate::fabric::valid_blake3_ref(actor_key_digest) {
        return Err(EpochAuthorityIssue::MalformedActorKeyDigest);
    }
    let excluded: alloc::collections::BTreeSet<&str> = excluded_nodes.iter().copied().collect();
    let mut best: Option<(String, &str)> = None;
    for node_id in &token.active_nodes {
        if excluded.contains(node_id.as_str()) {
            continue;
        }
        let mut framed = crate::shared::FramedHasher::new(ACTOR_PLACEMENT_SCORE_DOMAIN);
        framed.text("actor-key-digest", actor_key_digest);
        framed.text("node-id", node_id);
        let score = framed.finish();
        let should_replace = match &best {
            None => true,
            Some((best_score, best_node)) => {
                score > *best_score || (score == *best_score && node_id.as_str() < *best_node)
            }
        };
        if should_replace {
            best = Some((score, node_id.as_str()));
        }
    }
    best.map(|(_, node_id)| node_id.to_string()).ok_or(EpochAuthorityIssue::NoHealthyTargetNode)
}

/// Verifies that an actor owner is active in the Raft-committed epoch and that the presented
/// `(placement_epoch, incarnation_id)` exactly matches the enforced fence.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn verify_committed_owner_incarnation(check: OwnerIncarnationCheck<'_>) -> Result<(), EpochAuthorityIssue> {
    validate_committed_epoch_token(check.token)?;
    if check.token.unavailable_nodes.iter().any(|node| node == check.owner_node) {
        return Err(EpochAuthorityIssue::NodeUnavailable {
            node_id: check.owner_node.to_string(),
        });
    }
    if !check.token.active_nodes.iter().any(|node| node == check.owner_node) {
        return Err(EpochAuthorityIssue::NodeNotAdmitted {
            node_id: check.owner_node.to_string(),
        });
    }
    let has_valid_fence = check.expected_placement_epoch > 0 && check.expected_incarnation_id > 0;
    let is_fence_matched = check.presented_placement_epoch == check.expected_placement_epoch
        && check.presented_incarnation_id == check.expected_incarnation_id;
    if !has_valid_fence || !is_fence_matched {
        return Err(EpochAuthorityIssue::StaleIncarnationFence {
            expected_epoch: check.expected_placement_epoch,
            expected_incarnation: check.expected_incarnation_id,
            actual_epoch: check.presented_placement_epoch,
            actual_incarnation: check.presented_incarnation_id,
        });
    }
    Ok(())
}
