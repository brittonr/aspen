use super::super::DedupeLedgerPort;
use super::super::EvidenceProofPort;
use super::super::LinearizableHeadPort;

pub(super) fn hex_digest(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

pub(super) struct MockHeadPort {
    pub(super) anchor: super::super::LinearizableHeadAnchor,
}

impl LinearizableHeadPort for MockHeadPort {
    fn observe_linearizable_head(
        &mut self,
        _query: super::super::HeadQuery<'_>,
    ) -> Result<super::super::LinearizableHeadAnchor, super::super::ReplicationFailure> {
        Ok(self.anchor.clone())
    }
}

pub(super) struct MockEvidencePort {
    pub(super) reject_digest: Option<String>,
}

impl EvidenceProofPort for MockEvidencePort {
    fn verify_evidence_proof(
        &mut self,
        _anchor: &super::super::LinearizableHeadAnchor,
        proof: &super::super::ReplicatedArtifact,
    ) -> Result<(), super::super::ReplicationFailure> {
        if self.reject_digest.as_deref() == Some(proof.digest.as_str()) {
            return Err(super::super::ReplicationFailure::EvidenceProofRejected {
                proof_digest: proof.digest.clone(),
                reason: "signature invalid".to_string(),
            });
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct MockDedupePort {
    pub(super) seen: std::collections::BTreeSet<String>,
    pub(super) conflict_digest: Option<String>,
}

impl DedupeLedgerPort for MockDedupePort {
    fn record_artifact_delivery(
        &mut self,
        _anchor: &super::super::LinearizableHeadAnchor,
        artifact: &super::super::ReplicatedArtifact,
    ) -> Result<super::super::DedupeDeliveryOutcome, super::super::ReplicationFailure> {
        if self.conflict_digest.as_deref() == Some(artifact.digest.as_str()) {
            return Err(super::super::ReplicationFailure::DedupeConflict {
                artifact_digest: artifact.digest.clone(),
                reason: "payload conflict on reused sequence".to_string(),
            });
        }
        if self.seen.insert(artifact.digest.clone()) {
            Ok(super::super::DedupeDeliveryOutcome::First)
        } else {
            Ok(super::super::DedupeDeliveryOutcome::Duplicate)
        }
    }
}

pub(super) fn fixture_anchor() -> Result<super::super::LinearizableHeadAnchor, super::super::ReplicationFailure> {
    super::super::LinearizableHeadAnchor::new_sealed(super::super::LinearizableHeadAnchorInput {
        world_id: "world-prod-1".into(),
        branch_id: "main".into(),
        raft_term: 7,
        raft_commit_index: 42,
        quorum_node_ids: vec!["node-c".into(), "node-a".into(), "node-b".into()],
        head_commit_digest: hex_digest("world-commit-42"),
        prolly_root_digest: hex_digest("prolly-root-42"),
        witness_ref: hex_digest("witness-42"),
    })
}

pub(super) fn fixture_artifacts() -> Vec<super::super::ReplicatedArtifact> {
    let unchanged_leaf = hex_digest("prolly-leaf-unchanged");
    let changed_leaf = hex_digest("prolly-leaf-changed");
    let prolly_root = hex_digest("prolly-root-42");
    let commit = hex_digest("world-commit-42");
    let proof = hex_digest("derive-world-proof-42");

    let artifacts = vec![
        super::super::ReplicatedArtifact {
            kind: super::super::ReplicatedArtifactKind::ProllySubtree,
            digest: unchanged_leaf.clone(),
            parent_digests: Vec::new(),
            schema_id: "aspen.prolly-subtree.v1".into(),
            encoded_bytes: 512,
        },
        super::super::ReplicatedArtifact {
            kind: super::super::ReplicatedArtifactKind::ProllySubtree,
            digest: changed_leaf.clone(),
            parent_digests: Vec::new(),
            schema_id: "aspen.prolly-subtree.v1".into(),
            encoded_bytes: 768,
        },
        super::super::ReplicatedArtifact {
            kind: super::super::ReplicatedArtifactKind::ProllySubtree,
            digest: prolly_root.clone(),
            parent_digests: vec![unchanged_leaf, changed_leaf],
            schema_id: "aspen.prolly-subtree.v1".into(),
            encoded_bytes: 256,
        },
        super::super::ReplicatedArtifact {
            kind: super::super::ReplicatedArtifactKind::WorldCommit,
            digest: commit.clone(),
            parent_digests: vec![prolly_root],
            schema_id: "molten.derive-world-commit.v1".into(),
            encoded_bytes: 1024,
        },
        super::super::ReplicatedArtifact {
            kind: super::super::ReplicatedArtifactKind::DeriveWorldEvidenceProof,
            digest: proof,
            parent_digests: vec![commit],
            schema_id: "aspen.derive-world-evidence-proof.v1".into(),
            encoded_bytes: 384,
        },
    ];
    assert_eq!(artifacts.len(), 5);
    assert_eq!(artifacts[2].parent_digests.len(), 2);
    artifacts
}
