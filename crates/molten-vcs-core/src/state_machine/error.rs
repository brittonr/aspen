//! Typed fail-closed error definitions for [`super::VcsStateMachine`].

use alloc::string::String;
use core::fmt;

use serde::Deserialize;
use serde::Serialize;

use crate::model::VcsDigest;
use crate::model::VcsModelError;

/// Typed fail-closed errors from [`super::VcsStateMachine::apply_committed`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub enum VcsStateError {
    Model(VcsModelError),
    StaleLogIndex {
        last_applied: u64,
        incoming: u64,
    },
    StaleTerm {
        last_term: u64,
        incoming: u64,
    },
    CasMismatch {
        repo: String,
        ref_name: String,
        expected: Option<VcsDigest>,
        actual: Option<VcsDigest>,
    },
    RefAlreadyExists {
        repo: String,
        ref_name: String,
        existing_commit: VcsDigest,
    },
    ProtectedBranchProofMissing {
        repo: String,
        ref_name: String,
    },
    RevokedUcanGrant {
        grant_digest: VcsDigest,
    },
    ValenceReceiptMissing {
        repo: String,
        ref_name: String,
    },
    ProtectedPathApprovalMissing {
        repo: String,
        ref_name: String,
    },
    NonFastForward {
        repo: String,
        ref_name: String,
        old_commit: VcsDigest,
        new_commit: VcsDigest,
    },
    ConflictingJjOpId {
        repo: String,
        op_id: VcsDigest,
    },
    SelfParentJjOp {
        repo: String,
        op_id: VcsDigest,
    },
    CobEpochMismatch {
        repo: String,
        cob_type: String,
        object_id: String,
        expected: u64,
        actual: u64,
    },
    CobPayloadDigestMismatch {
        expected: VcsDigest,
        actual: VcsDigest,
    },
    WorkspaceLeaseConflict {
        workspace_id: String,
        holder_agent_id: String,
    },
    WorkspaceNotFound {
        workspace_id: String,
    },
    WorkspaceInactive {
        workspace_id: String,
    },
    WorkspaceOwnerMismatch {
        workspace_id: String,
        expected_agent: String,
        actual_agent: String,
    },
    StaleFenceToken {
        workspace_id: String,
        expected: u64,
        actual: u64,
    },
    WorkspaceLeaseExpired {
        workspace_id: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    InvalidLeaseTtl {
        workspace_id: String,
    },
    ArithmeticOverflow {
        field: String,
    },
}

impl From<VcsModelError> for VcsStateError {
    fn from(err: VcsModelError) -> Self {
        Self::Model(err)
    }
}

impl fmt::Display for VcsStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(err) => write!(f, "{err}"),
            Self::StaleLogIndex { last_applied, incoming } => {
                write!(f, "stale raft log index: incoming {incoming} <= last_applied {last_applied}")
            }
            Self::StaleTerm { last_term, incoming } => {
                write!(f, "stale raft term: incoming {incoming} < last_term {last_term}")
            }
            Self::CasMismatch {
                repo,
                ref_name,
                expected,
                actual,
            } => write!(f, "CAS mismatch on {repo} {ref_name}: expected {expected:?}, actual {actual:?}"),
            Self::RefAlreadyExists {
                repo,
                ref_name,
                existing_commit,
            } => write!(f, "ref {repo} {ref_name} already exists at {existing_commit}; use AdvanceRef"),
            Self::ProtectedBranchProofMissing { repo, ref_name } => {
                write!(f, "protected branch {repo} {ref_name} requires a ProofCarryingMergeBundle")
            }
            Self::RevokedUcanGrant { grant_digest } => {
                write!(f, "UCAN grant {grant_digest} has been revoked")
            }
            Self::ValenceReceiptMissing { repo, ref_name } => {
                write!(f, "protected branch {repo} {ref_name} requires a Valence receipt")
            }
            Self::ProtectedPathApprovalMissing { repo, ref_name } => {
                write!(f, "protected paths on {repo} {ref_name} require SE approval digest")
            }
            Self::NonFastForward {
                repo,
                ref_name,
                old_commit,
                new_commit,
            } => write!(
                f,
                "non-fast-forward update rejected on {repo} {ref_name}: {old_commit} is not an ancestor of {new_commit}"
            ),
            Self::ConflictingJjOpId { repo, op_id } => {
                write!(f, "conflicting jj operation payload for {repo} op_id {op_id}")
            }
            Self::SelfParentJjOp { repo, op_id } => {
                write!(f, "jj operation {op_id} in {repo} cannot list itself as a parent")
            }
            Self::CobEpochMismatch {
                repo,
                cob_type,
                object_id,
                expected,
                actual,
            } => write!(f, "COB epoch mismatch on {repo}/{cob_type}/{object_id}: expected {expected}, actual {actual}"),
            Self::CobPayloadDigestMismatch { expected, actual } => {
                write!(f, "COB payload digest mismatch: expected {expected}, actual {actual}")
            }
            Self::WorkspaceLeaseConflict {
                workspace_id,
                holder_agent_id,
            } => write!(f, "workspace `{workspace_id}` already has an active lease held by `{holder_agent_id}`"),
            Self::WorkspaceNotFound { workspace_id } => {
                write!(f, "workspace `{workspace_id}` not found")
            }
            Self::WorkspaceInactive { workspace_id } => {
                write!(f, "workspace `{workspace_id}` lease is inactive")
            }
            Self::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent,
                actual_agent,
            } => write!(f, "workspace `{workspace_id}` owned by `{expected_agent}`, not `{actual_agent}`"),
            Self::StaleFenceToken {
                workspace_id,
                expected,
                actual,
            } => write!(f, "stale fence token on workspace `{workspace_id}`: expected {expected}, actual {actual}"),
            Self::WorkspaceLeaseExpired {
                workspace_id,
                expires_at_tick,
                now_tick,
            } => write!(f, "workspace `{workspace_id}` lease expired at tick {expires_at_tick} (now {now_tick})"),
            Self::InvalidLeaseTtl { workspace_id } => {
                write!(f, "workspace `{workspace_id}` lease_ttl_ticks must be > 0")
            }
            Self::ArithmeticOverflow { field } => {
                write!(f, "arithmetic overflow while advancing `{field}`")
            }
        }
    }
}

impl core::error::Error for VcsStateError {}
