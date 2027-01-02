//! Proven committed-removal verification for advancing authoritative membership `C_auth` during
//! `recover-single-member-disk-loss` across dynamic reconfiguration.
//!
//! A rebuilding member MUST collect fresh post-loss reports from every other voter in `C_auth`.
//! Advancing `C_auth` past a removed voter `V` is permitted ONLY upon:
//! 1. Quorum proof from a strict majority of current `C_auth` voters attesting a committed config
//!    entry that removes `V`, OR
//! 2. A verified snapshot boundary (`ReplicaSnapshot` verified by [`ReplicaIdentity::snapshot_ref`]
//!    plus matching group/fencing/config bindings) whose configuration no longer contains `V`.
//!
//! Subset floors without proven committed removal are rejected fail-closed.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use crate::identity::ReplicaIdentity;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// One voter's post-loss attestation that a configuration removal entry is committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedRemovalAttestation {
    pub voter_id: super::types::NodeId,
    pub commit_index: u64,
    pub reported_term: u64,
}

/// Cryptographically / quorum-verifiable proof that `removed_voter` was committed out of `C_auth`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CommittedRemovalProof {
    /// A strict-majority quorum of voters in current `C_auth` attesting a committed removal entry.
    QuorumReports {
        removed_voter: super::types::NodeId,
        removal_entry: Box<super::types::ConfigLogEntry>,
        attestations: Vec<CommittedRemovalAttestation>,
    },
    /// A verified snapshot boundary whose committed configuration supersedes `C_auth` without
    /// `removed_voter`.
    SnapshotBoundary {
        removed_voter: super::types::NodeId,
        reporter_id: super::types::NodeId,
        snapshot: Box<crate::model::ReplicaSnapshot>,
        boundary: Box<super::types::SnapshotConfigBoundary>,
    },
}

/// Binding context required to verify a [`CommittedRemovalProof`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovalProofContext<'a> {
    pub group_binding_ref: &'a str,
    pub fencing_epoch: u64,
    pub min_safe_voters: u32,
}

/// Verify `proof` against `current_c_auth` and return the advanced authoritative configuration
/// `C_auth'` if and only if the removal is proven committed.
pub fn verify_committed_removal(
    current_c_auth: &super::types::MembershipConfig,
    proof: &CommittedRemovalProof,
    context: &RemovalProofContext<'_>,
    identity: &dyn ReplicaIdentity,
) -> Result<super::types::MembershipConfig, super::fault::ReconfigError> {
    super::checks::validate_membership_config(current_c_auth, context.min_safe_voters)?;
    debug_assert!(current_c_auth.config_epoch > 0);
    debug_assert!(context.min_safe_voters >= super::types::ABSOLUTE_MIN_VOTERS);
    match proof {
        CommittedRemovalProof::QuorumReports {
            removed_voter,
            removal_entry,
            attestations,
        } => verify_quorum_removal(current_c_auth, removed_voter, removal_entry, attestations, context.min_safe_voters),
        CommittedRemovalProof::SnapshotBoundary {
            removed_voter,
            reporter_id,
            snapshot,
            boundary,
        } => verify_snapshot_removal(
            current_c_auth,
            &SnapshotRemovalCheck {
                removed_voter,
                reporter_id,
                snapshot,
                boundary,
            },
            context,
            identity,
        ),
    }
}

struct SnapshotRemovalCheck<'a> {
    removed_voter: &'a str,
    reporter_id: &'a str,
    snapshot: &'a crate::model::ReplicaSnapshot,
    boundary: &'a super::types::SnapshotConfigBoundary,
}

fn verify_quorum_removal(
    current_c_auth: &super::types::MembershipConfig,
    removed_voter: &str,
    removal_entry: &super::types::ConfigLogEntry,
    attestations: &[CommittedRemovalAttestation],
    min_safe_voters: u32,
) -> Result<super::types::MembershipConfig, super::fault::ReconfigError> {
    let auth_voters = current_c_auth.voting_members();
    if !auth_voters.contains(removed_voter) {
        return Err(super::fault::ReconfigError::UnknownMember(removed_voter.to_owned()));
    }
    if !removal_entry.change.removes_voting_member() || removal_entry.change.target_node() != removed_voter {
        return Err(super::fault::ReconfigError::RemovedVoterStillPresent {
            removed_voter: removed_voter.to_owned(),
        });
    }
    super::checks::check_config_ref(&removal_entry.config.config_ref)?;
    if removal_entry.config.config_ref == current_c_auth.config_ref {
        return Err(super::fault::ReconfigError::DuplicateConfigRef {
            config_ref: removal_entry.config.config_ref.clone(),
        });
    }
    let expected_epoch =
        current_c_auth.config_epoch.checked_add(1).ok_or(super::fault::ReconfigError::EpochOverflow)?;
    if removal_entry.config.config_epoch != expected_epoch {
        return Err(super::fault::ReconfigError::NonMonotonicConfigEpoch {
            expected: expected_epoch,
            actual: removal_entry.config.config_epoch,
        });
    }
    super::checks::validate_change_against_config(current_c_auth, min_safe_voters, None, &removal_entry.change)?;
    let expected_config = super::checks::apply_change_to_config(
        current_c_auth,
        &removal_entry.change,
        expected_epoch,
        removal_entry.config.config_ref.clone(),
    );
    if removal_entry.config != expected_config {
        return Err(super::fault::ReconfigError::ConfigPayloadMismatch {
            log_index: removal_entry.log_index,
        });
    }
    if removal_entry.config.voting_members().contains(removed_voter) {
        return Err(super::fault::ReconfigError::RemovedVoterStillPresent {
            removed_voter: removed_voter.to_owned(),
        });
    }

    let required_quorum = current_c_auth.quorum_count();
    let attestation_count = count_valid_removal_attesters(&auth_voters, removal_entry, attestations);
    if attestation_count < required_quorum {
        return Err(super::fault::ReconfigError::UnprovenCommittedRemoval {
            removed_voter: removed_voter.to_owned(),
            required_quorum,
            attestations: attestation_count,
        });
    }
    debug_assert!(attestation_count >= required_quorum);
    debug_assert!(!removal_entry.config.voting_members().contains(removed_voter));
    Ok(removal_entry.config.clone())
}

fn count_valid_removal_attesters(
    auth_voters: &alloc::collections::BTreeSet<super::types::NodeId>,
    removal_entry: &super::types::ConfigLogEntry,
    attestations: &[CommittedRemovalAttestation],
) -> u32 {
    if removal_entry.log_index <= crate::model::INITIAL_COMMIT_INDEX || removal_entry.term <= crate::model::INITIAL_TERM
    {
        return 0;
    }
    let distinct_attesters: alloc::collections::BTreeSet<&str> = attestations
        .iter()
        .filter(|attestation| {
            auth_voters.contains(&attestation.voter_id)
                && attestation.commit_index >= removal_entry.log_index
                && attestation.reported_term >= removal_entry.term
        })
        .map(|attestation| attestation.voter_id.as_str())
        .collect();
    crate::model::count_u32(&distinct_attesters)
}

fn verify_snapshot_removal(
    current_c_auth: &super::types::MembershipConfig,
    check: &SnapshotRemovalCheck<'_>,
    context: &RemovalProofContext<'_>,
    identity: &dyn ReplicaIdentity,
) -> Result<super::types::MembershipConfig, super::fault::ReconfigError> {
    let auth_voters = current_c_auth.voting_members();
    if !auth_voters.contains(check.removed_voter) {
        return Err(super::fault::ReconfigError::UnknownMember(check.removed_voter.to_owned()));
    }
    if !auth_voters.contains(check.reporter_id) {
        return Err(super::fault::ReconfigError::UnknownMember(check.reporter_id.to_owned()));
    }
    super::checks::validate_membership_config(&check.boundary.config, context.min_safe_voters)?;
    if check.boundary.config.config_epoch <= current_c_auth.config_epoch {
        return Err(super::fault::ReconfigError::NonMonotonicConfigEpoch {
            expected: current_c_auth.config_epoch.saturating_add(1),
            actual: check.boundary.config.config_epoch,
        });
    }
    if check.boundary.config.voting_members().contains(check.removed_voter) {
        return Err(super::fault::ReconfigError::RemovedVoterStillPresent {
            removed_voter: check.removed_voter.to_owned(),
        });
    }
    let expected_snapshot_ref =
        identity
            .snapshot_ref(check.snapshot)
            .map_err(|_| super::fault::ReconfigError::SnapshotBoundaryMismatch {
                detail: "unable to compute canonical snapshot ref",
            })?;
    let is_binding_valid = check.snapshot.snapshot_ref == expected_snapshot_ref
        && check.snapshot.group_binding_ref == context.group_binding_ref
        && check.snapshot.fencing_epoch == context.fencing_epoch
        && check.snapshot.config_epoch == check.boundary.config.config_epoch
        && check.snapshot.membership_ref == check.boundary.config.config_ref
        && check.snapshot.last_included_index == check.boundary.last_included_index
        && check.snapshot.last_included_term == check.boundary.last_included_term
        && check.snapshot.last_included_index > crate::model::INITIAL_COMMIT_INDEX
        && check.snapshot.last_included_term > crate::model::INITIAL_TERM;
    if !is_binding_valid {
        return Err(super::fault::ReconfigError::SnapshotBoundaryMismatch {
            detail: "snapshot identity, binding, or boundary disagrees with SnapshotConfigBoundary",
        });
    }
    debug_assert_eq!(check.snapshot.snapshot_ref, expected_snapshot_ref);
    debug_assert!(!check.boundary.config.voting_members().contains(check.removed_voter));
    Ok(check.boundary.config.clone())
}
