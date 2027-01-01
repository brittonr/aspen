/// Exact typed fail-closed errors for linearizable world-mesh replication.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ReplicationFailure {
    UnsupportedSchema {
        field: &'static str,
        schema: String,
    },
    InvalidIdentifier {
        field: &'static str,
        value: String,
    },
    InvalidDigest {
        field: &'static str,
        value: String,
    },
    InsufficientQuorum {
        required: usize,
        observed: usize,
    },
    QuorumLimitExceeded {
        count: usize,
        max: usize,
    },
    DuplicateQuorumNode {
        node_id: String,
    },
    InvalidRaftCoordinates {
        term: u64,
        commit_index: u64,
    },
    HeadClaimDigestMismatch {
        expected: String,
        actual: String,
    },
    StaleRaftTerm {
        claimed_term: u64,
        linearizable_term: u64,
    },
    StaleRaftCommitIndex {
        claimed_index: u64,
        linearizable_index: u64,
    },
    HeadLinearizabilityMismatch {
        field: &'static str,
        claimed: String,
        observed: String,
    },
    EmptyArtifactSet,
    ArtifactCountExceeded {
        count: usize,
        max: usize,
    },
    InventoryCountExceeded {
        count: usize,
        max: usize,
    },
    ParentCountExceeded {
        artifact_digest: String,
        count: usize,
        max: usize,
    },
    DuplicateArtifactDigest {
        digest: String,
    },
    DanglingParentRef {
        artifact_digest: String,
        parent_digest: String,
    },
    MissingAnchoredWorldCommit {
        head_commit_digest: String,
    },
    MissingAnchoredProllyRoot {
        prolly_root_digest: String,
    },
    MissingEvidenceProof,
    EvidenceProofRejected {
        proof_digest: String,
        reason: String,
    },
    DedupeConflict {
        artifact_digest: String,
        reason: String,
    },
    DagProjectionFailed {
        reason: String,
    },
    CanonicalEncodingFailed {
        reason: String,
    },
    ReceiptDigestMismatch {
        expected: String,
        actual: String,
    },
}

impl std::fmt::Display for ReplicationFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema { field, schema } => write!(f, "unsupported {field} schema '{schema}'"),
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} identifier '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::InsufficientQuorum { required, observed } => fmt_insufficient_quorum(f, *required, *observed),
            Self::QuorumLimitExceeded { count, max } => write!(f, "quorum node count {count} exceeds maximum {max}"),
            Self::DuplicateQuorumNode { node_id } => write!(f, "duplicate quorum node '{node_id}'"),
            Self::InvalidRaftCoordinates { term, commit_index } => fmt_raft_coords(f, *term, *commit_index),
            Self::HeadClaimDigestMismatch { expected, actual } => {
                fmt_digest_mismatch(f, "head claim_digest", expected, actual)
            }
            Self::StaleRaftTerm {
                claimed_term,
                linearizable_term,
            } => write!(f, "stale Raft term {claimed_term} behind linearizable term {linearizable_term}"),
            Self::StaleRaftCommitIndex {
                claimed_index,
                linearizable_index,
            } => write!(f, "stale Raft commit index {claimed_index} behind linearizable index {linearizable_index}"),
            Self::HeadLinearizabilityMismatch {
                field,
                claimed,
                observed,
            } => write!(f, "linearizable head {field} mismatch: claimed {claimed}, observed {observed}"),
            Self::EmptyArtifactSet => write!(f, "world-mesh replication requires at least one artifact"),
            Self::ArtifactCountExceeded { count, max } => write!(f, "artifact count {count} exceeds maximum {max}"),
            Self::InventoryCountExceeded { count, max } => {
                write!(f, "local inventory digest count {count} exceeds maximum {max}")
            }
            Self::ParentCountExceeded {
                artifact_digest,
                count,
                max,
            } => write!(f, "artifact {artifact_digest} parent count {count} exceeds maximum {max}"),
            Self::DuplicateArtifactDigest { digest } => write!(f, "duplicate artifact digest {digest}"),
            Self::DanglingParentRef {
                artifact_digest,
                parent_digest,
            } => write!(f, "artifact {artifact_digest} references unknown parent {parent_digest}"),
            Self::MissingAnchoredWorldCommit { head_commit_digest } => {
                fmt_missing_anchor(f, "world commit", head_commit_digest)
            }
            Self::MissingAnchoredProllyRoot { prolly_root_digest } => {
                fmt_missing_anchor(f, "Prolly root", prolly_root_digest)
            }
            Self::MissingEvidenceProof => {
                write!(f, "world-mesh replication requires at least one Derive-the-World evidence proof")
            }
            Self::EvidenceProofRejected { proof_digest, reason } => {
                write!(f, "Derive-the-World evidence proof {proof_digest} rejected: {reason}")
            }
            Self::DedupeConflict {
                artifact_digest,
                reason,
            } => write!(f, "deduplication conflict for artifact {artifact_digest}: {reason}"),
            Self::DagProjectionFailed { reason } => write!(f, "DAG projection failed: {reason}"),
            Self::CanonicalEncodingFailed { reason } => write!(f, "canonical Preserves encoding failed: {reason}"),
            Self::ReceiptDigestMismatch { expected, actual } => {
                fmt_digest_mismatch(f, "world-mesh receipt_digest", expected, actual)
            }
        }
    }
}

fn fmt_insufficient_quorum(f: &mut std::fmt::Formatter<'_>, required: usize, observed: usize) -> std::fmt::Result {
    write!(f, "linearizable head requires at least {required} quorum nodes, observed {observed}")
}

fn fmt_raft_coords(f: &mut std::fmt::Formatter<'_>, term: u64, commit_index: u64) -> std::fmt::Result {
    write!(f, "invalid Raft linearizable coordinates term={term} commit_index={commit_index}")
}

fn fmt_digest_mismatch(f: &mut std::fmt::Formatter<'_>, label: &str, expected: &str, actual: &str) -> std::fmt::Result {
    write!(f, "{label} mismatch: expected {expected}, actual {actual}")
}

fn fmt_missing_anchor(f: &mut std::fmt::Formatter<'_>, label: &str, digest: &str) -> std::fmt::Result {
    write!(f, "anchored {label} {digest} missing from replicated DAG and local inventory")
}

impl std::error::Error for ReplicationFailure {}
