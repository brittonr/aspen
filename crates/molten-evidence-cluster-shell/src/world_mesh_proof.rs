//! Signed Derive-the-World replication evidence proof envelopes anchored to Raft linearizable
//! world heads (`r[aspen.w9.dag_sync_raft_mesh]`).

use std::fmt;

use preserves::IOValue;

use crate::proofs::PASS_EVIDENCE_PURPOSE;
use crate::proofs::SignReceiptInput;
use crate::proofs::SignedReceipt;
use crate::proofs::VerifySignedReceiptPolicy;
use crate::proofs::sign_receipt;
use crate::proofs::verify_signed_receipt_with_policy;

/// Canonical schema identifier for Wave 9 world-mesh evidence proofs.
pub const WORLD_MESH_PROOF_SCHEMA_V1: &str = "aspen.derive-world-mesh-proof.v1";

/// Canonical Preserves record label for world-mesh evidence proofs.
pub const WORLD_MESH_PROOF_RECORD: &str = "aspen-world-mesh-evidence-proof-v1";

/// Maximum replicated artifact refs bound into one signed evidence proof envelope.
pub const MAX_PROOF_ARTIFACT_REFS: usize = 512;

const MAX_IDENTIFIER_BYTES: usize = 128;

/// Exact typed fail-closed errors for Derive-the-World mesh evidence proofs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldMeshProofError {
    InvalidIdentifier { field: &'static str, value: String },
    InvalidContentRef { field: &'static str, value: String },
    InvalidRaftCoordinates { raft_term: u64, raft_commit_index: u64 },
    EmptyArtifactRefs,
    ArtifactRefLimitExceeded { count: usize, max: usize },
    SigningFailed { reason: String },
    VerificationFailed { reason: String },
}

impl fmt::Display for WorldMeshProofError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
    pub payload_value: IOValue,
    pub signed_envelope: IOValue,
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
    signer: &str,
    trust_root: &str,
    key: &str,
    parents: &[String],
) -> Result<SignedWorldMeshProof, WorldMeshProofError> {
    let payload_value = encode_payload_value(payload)?;
    let subject_ref =
        molten_preserves_shell::canonical_hash(&payload_value).map_err(|err| WorldMeshProofError::SigningFailed {
            reason: err.to_string(),
        })?;
    let signed_envelope = sign_receipt(&SignReceiptInput {
        receipt: &payload_value,
        signer,
        purpose: PASS_EVIDENCE_PURPOSE,
        trust_root,
        key,
        parents,
    })
    .map_err(|err| WorldMeshProofError::SigningFailed {
        reason: err.to_string(),
    })?;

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
    signed_envelope: &IOValue,
    expected_payload: &WorldMeshProofPayload,
    expected_signer: &str,
    trust_root: &str,
    key: &str,
) -> Result<SignedReceipt, WorldMeshProofError> {
    let expected_value = encode_payload_value(expected_payload)?;
    let expected_subject_ref = molten_preserves_shell::canonical_hash(&expected_value).map_err(|err| {
        WorldMeshProofError::VerificationFailed {
            reason: err.to_string(),
        }
    })?;

    verify_signed_receipt_with_policy(signed_envelope, &VerifySignedReceiptPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root,
        key,
        expected_signer: Some(expected_signer),
        expected_subject_ref: Some(&expected_subject_ref),
    })
    .map_err(|err| WorldMeshProofError::VerificationFailed {
        reason: err.to_string(),
    })
}

fn encode_payload_value(payload: &WorldMeshProofPayload) -> Result<IOValue, WorldMeshProofError> {
    validate_id("world_id", &payload.world_id)?;
    validate_id("branch_id", &payload.branch_id)?;
    if payload.raft_term == 0 || payload.raft_commit_index == 0 {
        return Err(WorldMeshProofError::InvalidRaftCoordinates {
            raft_term: payload.raft_term,
            raft_commit_index: payload.raft_commit_index,
        });
    }
    validate_ref("head_claim_ref", &payload.head_claim_ref)?;
    validate_ref("world_commit_ref", &payload.world_commit_ref)?;
    validate_ref("prolly_root_ref", &payload.prolly_root_ref)?;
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
        validate_ref("replicated_artifact_ref", artifact_ref)?;
        crate::bounded::push(&mut canonical_refs, artifact_ref.clone(), MAX_PROOF_ARTIFACT_REFS, "mesh proof artifact")
            .map_err(|_| WorldMeshProofError::ArtifactRefLimitExceeded {
                count: canonical_refs.len().saturating_add(1),
                max: MAX_PROOF_ARTIFACT_REFS,
            })?;
    }
    canonical_refs.sort();
    canonical_refs.dedup();

    let ref_values: Vec<IOValue> = canonical_refs.iter().map(molten_preserves_shell::string).collect();
    Ok(molten_preserves_shell::record(WORLD_MESH_PROOF_RECORD, vec![
        molten_preserves_shell::record("schema", vec![molten_preserves_shell::string(WORLD_MESH_PROOF_SCHEMA_V1)]),
        molten_preserves_shell::record("world-id", vec![molten_preserves_shell::string(&payload.world_id)]),
        molten_preserves_shell::record("branch-id", vec![molten_preserves_shell::string(&payload.branch_id)]),
        molten_preserves_shell::record("raft-term", vec![IOValue::new(payload.raft_term)]),
        molten_preserves_shell::record("raft-commit-index", vec![IOValue::new(payload.raft_commit_index)]),
        molten_preserves_shell::record("head-claim-ref", vec![molten_preserves_shell::string(&payload.head_claim_ref)]),
        molten_preserves_shell::record("world-commit-ref", vec![molten_preserves_shell::string(
            &payload.world_commit_ref,
        )]),
        molten_preserves_shell::record("prolly-root-ref", vec![molten_preserves_shell::string(
            &payload.prolly_root_ref,
        )]),
        molten_preserves_shell::record("replicated-artifact-refs", vec![IOValue::new(ref_values)]),
    ]))
}

fn validate_id(field: &'static str, value: &str) -> Result<(), WorldMeshProofError> {
    let valid = !value.is_empty()
        && value.len() <= MAX_IDENTIFIER_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !valid {
        return Err(WorldMeshProofError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_ref(field: &'static str, value: &str) -> Result<(), WorldMeshProofError> {
    molten_preserves_shell::validate_content_ref(value).map_err(|_| WorldMeshProofError::InvalidContentRef {
        field,
        value: value.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content_ref(label: &str) -> String {
        molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
    }

    fn fixture_payload() -> WorldMeshProofPayload {
        WorldMeshProofPayload {
            world_id: "world-prod-1".into(),
            branch_id: "main".into(),
            raft_term: 5,
            raft_commit_index: 99,
            head_claim_ref: content_ref("head-claim-99"),
            world_commit_ref: content_ref("world-commit-99"),
            prolly_root_ref: content_ref("prolly-root-99"),
            replicated_artifact_refs: vec![content_ref("subtree-b"), content_ref("subtree-a")],
        }
    }

    #[test]
    // r[verify aspen.w9.dag_sync_raft_mesh]
    fn seals_and_verifies_world_mesh_proof_deterministically_and_fails_closed_on_tampering()
    -> Result<(), WorldMeshProofError> {
        let payload = fixture_payload();
        let mut reordered = payload.clone();
        reordered.replicated_artifact_refs.reverse();

        let sealed_a = seal_world_mesh_proof(&payload, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[])?;
        let sealed_b = seal_world_mesh_proof(&reordered, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[])?;
        assert_eq!(sealed_a.subject_ref, sealed_b.subject_ref);

        let verified = verify_world_mesh_proof(
            &sealed_a.signed_envelope,
            &payload,
            "aspen-fleet-signer",
            "fleet-root-1",
            "secret-key-1",
        )?;
        assert_eq!(verified.subject_ref, sealed_a.subject_ref);

        // Wrong key fails closed.
        assert!(matches!(
            verify_world_mesh_proof(
                &sealed_a.signed_envelope,
                &payload,
                "aspen-fleet-signer",
                "fleet-root-1",
                "wrong-key",
            ),
            Err(WorldMeshProofError::VerificationFailed { .. })
        ));

        // Tampered expected payload (different prolly root) fails closed.
        let mut tampered_payload = payload.clone();
        tampered_payload.prolly_root_ref = content_ref("prolly-root-forged");
        assert!(matches!(
            verify_world_mesh_proof(
                &sealed_a.signed_envelope,
                &tampered_payload,
                "aspen-fleet-signer",
                "fleet-root-1",
                "secret-key-1",
            ),
            Err(WorldMeshProofError::VerificationFailed { .. })
        ));

        // Empty artifact refs fails closed.
        let mut empty = payload.clone();
        empty.replicated_artifact_refs.clear();
        assert_eq!(
            seal_world_mesh_proof(&empty, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[]),
            Err(WorldMeshProofError::EmptyArtifactRefs)
        );

        // Oversized artifact refs fails closed.
        let mut oversized = payload;
        oversized.replicated_artifact_refs =
            (0..=MAX_PROOF_ARTIFACT_REFS).map(|idx| content_ref(&format!("artifact-{idx}"))).collect();
        assert_eq!(
            seal_world_mesh_proof(&oversized, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[]),
            Err(WorldMeshProofError::ArtifactRefLimitExceeded {
                count: MAX_PROOF_ARTIFACT_REFS + 1,
                max: MAX_PROOF_ARTIFACT_REFS,
            })
        );
        Ok(())
    }
}
