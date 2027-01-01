//! Data model, typed fail-closed errors, and explicit effect ports for linearizable world-mesh
//! DAG replication.

mod error;
mod ports;

use std::collections::BTreeSet;

pub use error::WorldMeshError;
pub use ports::DedupeDeliveryOutcome;
pub use ports::DedupeLedgerPort;
pub use ports::EvidenceProofPort;
pub use ports::LinearizableHeadPort;

use super::MAX_ARTIFACT_PARENTS;
use super::MAX_IDENTIFIER_BYTES;
use super::MAX_QUORUM_NODES;
use super::MIN_RAFT_QUORUM_NODES;
use super::WORLD_MESH_HEAD_CLAIM_SCHEMA_V1;
use super::WORLD_MESH_HEAD_DOMAIN_V1;
use crate::CanonicalDagRecord;

const BLAKE3_HEX_LEN: usize = 64;

/// Artifact classes replicated across the Wave 9 linearizable world DAG mesh.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[octet::sealed_enum]
pub enum WorldArtifactKind {
    WorldCommit,
    ProllySubtree,
    DeriveWorldEvidenceProof,
}

impl WorldArtifactKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorldCommit => "world-commit",
            Self::ProllySubtree => "prolly-subtree",
            Self::DeriveWorldEvidenceProof => "derive-world-evidence-proof",
        }
    }
}

/// Raft-linearized `CanonicalWorldHeadClaim` head descriptor anchoring DAG replication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinearizableHeadAnchor {
    pub schema: String,
    pub world_id: String,
    pub branch_id: String,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub quorum_node_ids: Vec<String>,
    pub head_commit_digest: String,
    pub prolly_root_digest: String,
    pub witness_ref: String,
    pub claim_digest: String,
}

/// Input payload used to construct and seal a [`LinearizableHeadAnchor`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinearizableHeadAnchorInput {
    pub world_id: String,
    pub branch_id: String,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub quorum_node_ids: Vec<String>,
    pub head_commit_digest: String,
    pub prolly_root_digest: String,
    pub witness_ref: String,
}

impl LinearizableHeadAnchor {
    /// Construct and deterministically seal a linearizable head anchor.
    ///
    /// # Errors
    /// Fails closed on malformed identifiers, invalid BLAKE3 digests, invalid Raft coordinates,
    /// insufficient quorum, or duplicate quorum nodes.
    pub fn new_sealed(input: LinearizableHeadAnchorInput) -> Result<Self, WorldMeshError> {
        let mut anchor = Self {
            schema: WORLD_MESH_HEAD_CLAIM_SCHEMA_V1.to_string(),
            world_id: input.world_id,
            branch_id: input.branch_id,
            raft_term: input.raft_term,
            raft_commit_index: input.raft_commit_index,
            quorum_node_ids: input.quorum_node_ids,
            head_commit_digest: input.head_commit_digest,
            prolly_root_digest: input.prolly_root_digest,
            witness_ref: input.witness_ref,
            claim_digest: String::new(),
        };
        anchor.validate_fields()?;
        anchor.quorum_node_ids.sort();
        anchor.claim_digest = anchor.compute_claim_digest()?;
        Ok(anchor)
    }

    /// Recompute the order-independent domain-separated BLAKE3 digest of this head anchor.
    ///
    /// # Errors
    /// Fails closed if any field is malformed.
    pub fn compute_claim_digest(&self) -> Result<String, WorldMeshError> {
        let sorted_quorum = self.validate_fields()?;
        let mut hasher = blake3::Hasher::new_derive_key(WORLD_MESH_HEAD_DOMAIN_V1);
        update_field(&mut hasher, self.schema.as_bytes());
        update_field(&mut hasher, self.world_id.as_bytes());
        update_field(&mut hasher, self.branch_id.as_bytes());
        hasher.update(&self.raft_term.to_be_bytes());
        hasher.update(&self.raft_commit_index.to_be_bytes());
        hasher.update(&(sorted_quorum.len() as u64).to_be_bytes());
        for node in &sorted_quorum {
            update_field(&mut hasher, node.as_bytes());
        }
        update_field(&mut hasher, self.head_commit_digest.as_bytes());
        update_field(&mut hasher, self.prolly_root_digest.as_bytes());
        update_field(&mut hasher, self.witness_ref.as_bytes());
        Ok(hasher.finalize().to_hex().to_string())
    }

    /// Validate all fields and verify `claim_digest` fail-closed.
    ///
    /// # Errors
    /// Returns [`WorldMeshError`] on any schema, quorum, coordinate, or digest violation.
    pub fn validate(&self) -> Result<(), WorldMeshError> {
        let expected = self.compute_claim_digest()?;
        validate_hex_64("claim_digest", &self.claim_digest)?;
        if self.claim_digest != expected {
            return Err(WorldMeshError::HeadClaimDigestMismatch {
                expected,
                actual: self.claim_digest.clone(),
            });
        }
        Ok(())
    }

    fn validate_fields(&self) -> Result<Vec<String>, WorldMeshError> {
        if self.schema != WORLD_MESH_HEAD_CLAIM_SCHEMA_V1 {
            return Err(WorldMeshError::UnsupportedSchema {
                field: "head_anchor",
                schema: self.schema.clone(),
            });
        }
        validate_identifier("world_id", &self.world_id)?;
        validate_identifier("branch_id", &self.branch_id)?;
        if self.raft_term == 0 || self.raft_commit_index == 0 {
            return Err(WorldMeshError::InvalidRaftCoordinates {
                term: self.raft_term,
                commit_index: self.raft_commit_index,
            });
        }
        if self.quorum_node_ids.len() < MIN_RAFT_QUORUM_NODES {
            return Err(WorldMeshError::InsufficientQuorum {
                required: MIN_RAFT_QUORUM_NODES,
                observed: self.quorum_node_ids.len(),
            });
        }
        if self.quorum_node_ids.len() > MAX_QUORUM_NODES {
            return Err(WorldMeshError::QuorumLimitExceeded {
                count: self.quorum_node_ids.len(),
                max: MAX_QUORUM_NODES,
            });
        }
        let mut seen = BTreeSet::new();
        for node_id in &self.quorum_node_ids {
            validate_identifier("quorum_node_id", node_id)?;
            if !seen.insert(node_id.clone()) {
                return Err(WorldMeshError::DuplicateQuorumNode {
                    node_id: node_id.clone(),
                });
            }
        }
        validate_hex_64("head_commit_digest", &self.head_commit_digest)?;
        validate_hex_64("prolly_root_digest", &self.prolly_root_digest)?;
        validate_hex_64("witness_ref", &self.witness_ref)?;
        Ok(seen.into_iter().collect())
    }
}

/// One content-addressed artifact replicated over the world DAG mesh.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplicatedWorldArtifact {
    pub kind: WorldArtifactKind,
    pub digest: String,
    pub parent_digests: Vec<String>,
    pub schema_id: String,
    pub encoded_bytes: u64,
}

impl ReplicatedWorldArtifact {
    /// Validate artifact digest, schema identifier, and bounded parent links fail-closed.
    ///
    /// # Errors
    /// Returns [`WorldMeshError`] on malformed digests, invalid schema, or parent bound overflow.
    pub fn validate(&self) -> Result<(), WorldMeshError> {
        validate_hex_64("artifact.digest", &self.digest)?;
        validate_identifier("artifact.schema_id", &self.schema_id)?;
        if self.parent_digests.len() > MAX_ARTIFACT_PARENTS {
            return Err(WorldMeshError::ParentCountExceeded {
                artifact_digest: self.digest.clone(),
                count: self.parent_digests.len(),
                max: MAX_ARTIFACT_PARENTS,
            });
        }
        for parent in &self.parent_digests {
            validate_hex_64("artifact.parent_digest", parent)?;
        }
        Ok(())
    }
}

/// Deterministic, canonical Preserves receipt emitted upon linearizable world-mesh replication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldMeshReplicationReceipt {
    pub schema: String,
    pub world_id: String,
    pub branch_id: String,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub head_claim_digest: String,
    pub head_commit_digest: String,
    pub prolly_root_digest: String,
    pub dag_root_refs: Vec<String>,
    pub replicated_digests: Vec<String>,
    pub early_cutoff_skipped_digests: Vec<String>,
    pub deduplicated_digests: Vec<String>,
    pub verified_evidence_proof_digests: Vec<String>,
    pub receipt_digest: String,
    pub canonical_record: CanonicalDagRecord,
}

pub(super) fn validate_hex_64(field: &'static str, value: &str) -> Result<(), WorldMeshError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(WorldMeshError::InvalidDigest {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

pub(super) fn validate_identifier(field: &'static str, value: &str) -> Result<(), WorldMeshError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_IDENTIFIER_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(WorldMeshError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

pub(super) fn update_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}
