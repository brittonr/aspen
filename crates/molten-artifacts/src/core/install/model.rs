use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactImpactQueryReceipt {
    pub query_ref: String,
    pub decision: String,
    pub direct_dependents: Vec<String>,
    pub transitive_dependents: Vec<String>,
    pub redacted_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshotDraftInput {
    pub namespace_scope: String,
    pub snapshot_id: String,
    pub artifact_refs: Vec<String>,
    pub artifact_set_ref: Option<String>,
    pub doc_refs: Vec<String>,
    pub transcript_refs: Vec<String>,
    pub expected_receipt_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub migration_refs: Vec<String>,
    pub upgrade_session_refs: Vec<String>,
    pub rollback_refs: Vec<String>,
    pub cutover_refs: Vec<String>,
    pub caveats: Vec<String>,
    pub non_claims: Vec<String>,
    pub redaction_profile_ref: Option<String>,
    pub signature_refs: Vec<String>,
    pub stale_evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshotValueInput {
    pub namespace_scope: String,
    pub snapshot_id: String,
    pub artifact_refs: Vec<String>,
    pub artifact_set_ref: Option<String>,
    pub dependency_closure_digest: String,
    pub dependency_index_ref: String,
    pub doc_refs: Vec<String>,
    pub transcript_refs: Vec<String>,
    pub expected_receipt_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub migration_refs: Vec<String>,
    pub upgrade_session_refs: Vec<String>,
    pub rollback_refs: Vec<String>,
    pub cutover_refs: Vec<String>,
    pub caveats: Vec<String>,
    pub non_claims: Vec<String>,
    pub redaction_profile_ref: Option<String>,
    pub signature_subject_ref: String,
    pub signature_refs: Vec<String>,
    pub stale_evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshot {
    pub snapshot_ref: String,
    pub namespace_scope: String,
    pub snapshot_id: String,
    pub artifact_refs: Vec<String>,
    pub artifact_set_ref: Option<String>,
    pub dependency_closure_digest: String,
    pub dependency_index_ref: String,
    pub doc_refs: Vec<String>,
    pub transcript_refs: Vec<String>,
    pub expected_receipt_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub migration_refs: Vec<String>,
    pub upgrade_session_refs: Vec<String>,
    pub rollback_refs: Vec<String>,
    pub cutover_refs: Vec<String>,
    pub caveats: Vec<String>,
    pub non_claims: Vec<String>,
    pub redaction_profile_ref: Option<String>,
    pub signature_subject_ref: String,
    pub signature_refs: Vec<String>,
    pub stale_evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshotInstallInput {
    pub snapshot: ReleaseSnapshotDraftInput,
    pub installer_ref: String,
    pub capability_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshotInstall {
    pub artifact_ref: String,
    pub snapshot: ReleaseSnapshot,
    pub install: ArtifactInstall,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshotVerifyInput {
    pub snapshot_ref: String,
    pub required_caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSnapshotVerifyReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub snapshot_ref: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannelUpdateInput {
    pub channel: String,
    pub snapshot_ref: String,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannelUpdate {
    pub pointer: ArtifactNamePointer,
    pub receipt_ref: String,
    pub receipt_value: IoValue,
}
