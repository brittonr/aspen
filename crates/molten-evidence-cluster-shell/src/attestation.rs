//! Signed Derive-the-World replication evidence proof envelopes anchored to Raft linearizable
//! world heads (`r[aspen.w9.dag_sync_raft_mesh]`).

/// Canonical schema identifier for Wave 9 world-mesh evidence proofs.
pub const WORLD_MESH_PROOF_SCHEMA_V1: &str = "aspen.derive-world-mesh-proof.v1";

/// Canonical Preserves record label for world-mesh evidence proofs.
pub const WORLD_MESH_PROOF_RECORD: &str = "aspen-world-mesh-evidence-proof-v1";

/// Maximum replicated artifact refs bound into one signed evidence proof envelope.
pub const MAX_PROOF_ARTIFACT_REFS: usize = 512;

const MAX_IDENTIFIER_BYTES: usize = 128;

/// Exact typed fail-closed errors for Derive-the-World mesh evidence proofs.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum WorldMeshProofError {
    InvalidIdentifier { field: &'static str, value: String },
    InvalidContentRef { field: &'static str, value: String },
    InvalidRaftCoordinates { raft_term: u64, raft_commit_index: u64 },
    EmptyArtifactRefs,
    ArtifactRefLimitExceeded { count: usize, max: usize },
    SigningFailed { reason: String },
    VerificationFailed { reason: String },
}

impl std::fmt::Display for WorldMeshProofError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidContentRef { field, value } => write!(f, "invalid content ref for {field}: '{value}'"),
            Self::InvalidRaftCoordinates {
                raft_term,
                raft_commit_index,
            } => write!(f, "invalid Raft coordinates term={raft_term} commit_index={raft_commit_index}"),
            Self::EmptyArtifactRefs => write!(f, "world-mesh proof requires at least one replicated artifact ref"),
            Self::ArtifactRefLimitExceeded { count, max } => {
                write!(f, "artifact ref count {count} exceeds maximum {max}")
            }
            Self::SigningFailed { reason } => write!(f, "world-mesh proof signing failed: {reason}"),
            Self::VerificationFailed { reason } => write!(f, "world-mesh proof verification failed: {reason}"),
        }
    }
}

impl std::error::Error for WorldMeshProofError {}

/// Payload binding a Raft-linearized world head and its replicated Prolly/commit artifacts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldMeshProofPayload {
    pub world_id: String,
    pub branch_id: String,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub head_claim_ref: String,
    pub world_commit_ref: String,
    pub prolly_root_ref: String,
    pub replicated_artifact_refs: Vec<String>,
}

/// Signed canonical Preserves evidence proof envelope ready for fleet DAG replication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignedWorldMeshProof {
    pub subject_ref: String,
    pub payload_value: preserves::IOValue,
    pub signed_envelope: preserves::IOValue,
}

/// Signing and verification identity/key context for world-mesh evidence proofs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldMeshSigningContext<'a> {
    pub signer: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
}

/// Seal a [`WorldMeshProofPayload`] into a signed canonical Preserves evidence proof using
/// `molten-evidence-proof-core`.
///
/// Order-independent across `replicated_artifact_refs` (sorted and deduplicated canonically).
///
/// # Errors
/// Fails closed on malformed identifiers/refs, zero Raft coordinates, empty or oversized artifact
/// sets, or signing failure.
// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn seal_world_mesh_proof(
    payload: &WorldMeshProofPayload,
    signing: &WorldMeshSigningContext<'_>,
    parents: &[String],
) -> Result<SignedWorldMeshProof, WorldMeshProofError> {
    let payload_value = encode_payload_value(payload)?;
    let subject_ref =
        molten_preserves_shell::canonical_hash(&payload_value).map_err(|err| WorldMeshProofError::SigningFailed {
            reason: err.to_string(),
        })?;
    let signed_envelope = crate::proofs::sign_receipt(&crate::proofs::SignReceiptInput {
        receipt: &payload_value,
        signer: signing.signer,
        purpose: crate::proofs::PASS_EVIDENCE_PURPOSE,
        trust_root: signing.trust_root,
        key: signing.key,
        parents,
    })
    .map_err(|err| WorldMeshProofError::SigningFailed {
        reason: err.to_string(),
    })?;

    debug_assert!(!subject_ref.is_empty());
    debug_assert!(subject_ref.starts_with("blake3:"));
    Ok(SignedWorldMeshProof {
        subject_ref,
        payload_value,
        signed_envelope,
    })
}

/// Fail-closed verification of a signed Derive-the-World mesh evidence proof against the expected
/// payload, signer, trust root, and key.
///
/// # Errors
/// Returns [`WorldMeshProofError`] if payload validation fails, subject hash differs, or signature
/// / trust-root / signer verification fails.
// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn verify_world_mesh_proof(
    signed_envelope: &preserves::IOValue,
    expected_payload: &WorldMeshProofPayload,
    expected: &WorldMeshSigningContext<'_>,
) -> Result<crate::proofs::SignedReceipt, WorldMeshProofError> {
    let expected_value = encode_payload_value(expected_payload)?;
    let expected_subject_ref = molten_preserves_shell::canonical_hash(&expected_value).map_err(|err| {
        WorldMeshProofError::VerificationFailed {
            reason: err.to_string(),
        }
    })?;

    crate::proofs::verify_signed_receipt_with_policy(signed_envelope, &crate::proofs::VerifySignedReceiptPolicy {
        required_purpose: crate::proofs::PASS_EVIDENCE_PURPOSE,
        trust_root: expected.trust_root,
        key: expected.key,
        expected_signer: Some(expected.signer),
        expected_subject_ref: Some(&expected_subject_ref),
    })
    .map_err(|err| WorldMeshProofError::VerificationFailed {
        reason: err.to_string(),
    })
}

fn encode_payload_value(payload: &WorldMeshProofPayload) -> Result<preserves::IOValue, WorldMeshProofError> {
    let label = molten_preserves_shell::FieldLabel;
    validate_id(label("world_id"), &payload.world_id)?;
    validate_id(label("branch_id"), &payload.branch_id)?;
    if payload.raft_term == 0 || payload.raft_commit_index == 0 {
        return Err(WorldMeshProofError::InvalidRaftCoordinates {
            raft_term: payload.raft_term,
            raft_commit_index: payload.raft_commit_index,
        });
    }
    validate_ref(label("head_claim_ref"), &payload.head_claim_ref)?;
    validate_ref(label("world_commit_ref"), &payload.world_commit_ref)?;
    validate_ref(label("prolly_root_ref"), &payload.prolly_root_ref)?;
    if payload.replicated_artifact_refs.is_empty() {
        return Err(WorldMeshProofError::EmptyArtifactRefs);
    }
    if payload.replicated_artifact_refs.len() > MAX_PROOF_ARTIFACT_REFS {
        return Err(WorldMeshProofError::ArtifactRefLimitExceeded {
            count: payload.replicated_artifact_refs.len(),
            max: MAX_PROOF_ARTIFACT_REFS,
        });
    }

    let mut canonical_refs = Vec::new();
    for artifact_ref in &payload.replicated_artifact_refs {
        validate_ref(label("replicated_artifact_ref"), artifact_ref)?;
        crate::bounded::push(&mut canonical_refs, artifact_ref.clone(), MAX_PROOF_ARTIFACT_REFS, "mesh proof artifact")
            .map_err(|_| WorldMeshProofError::ArtifactRefLimitExceeded {
                count: canonical_refs.len().saturating_add(1),
                max: MAX_PROOF_ARTIFACT_REFS,
            })?;
    }
    canonical_refs.sort();
    canonical_refs.dedup();
    debug_assert!(!canonical_refs.is_empty());
    debug_assert!(canonical_refs.len() <= MAX_PROOF_ARTIFACT_REFS);

    let ref_values: Vec<preserves::IOValue> = canonical_refs.iter().map(molten_preserves_shell::string).collect();
    Ok(molten_preserves_shell::record(WORLD_MESH_PROOF_RECORD, vec![
        molten_preserves_shell::record("schema", vec![molten_preserves_shell::string(WORLD_MESH_PROOF_SCHEMA_V1)]),
        molten_preserves_shell::record("world-id", vec![molten_preserves_shell::string(&payload.world_id)]),
        molten_preserves_shell::record("branch-id", vec![molten_preserves_shell::string(&payload.branch_id)]),
        molten_preserves_shell::record("raft-term", vec![preserves::IOValue::new(payload.raft_term)]),
        molten_preserves_shell::record("raft-commit-index", vec![preserves::IOValue::new(payload.raft_commit_index)]),
        molten_preserves_shell::record("head-claim-ref", vec![molten_preserves_shell::string(&payload.head_claim_ref)]),
        molten_preserves_shell::record("world-commit-ref", vec![molten_preserves_shell::string(
            &payload.world_commit_ref,
        )]),
        molten_preserves_shell::record("prolly-root-ref", vec![molten_preserves_shell::string(
            &payload.prolly_root_ref,
        )]),
        molten_preserves_shell::record("replicated-artifact-refs", vec![preserves::IOValue::new(ref_values)]),
    ]))
}

fn validate_id(field: molten_preserves_shell::FieldLabel<'static>, value: &str) -> Result<(), WorldMeshProofError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_IDENTIFIER_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(WorldMeshProofError::InvalidIdentifier {
            field: field.0,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_ref(field: molten_preserves_shell::FieldLabel<'static>, value: &str) -> Result<(), WorldMeshProofError> {
    molten_preserves_shell::validate_content_ref(value).map_err(|_| WorldMeshProofError::InvalidContentRef {
        field: field.0,
        value: value.to_string(),
    })
}

#[cfg(test)]
mod tests;
