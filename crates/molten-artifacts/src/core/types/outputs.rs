use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactRecord {
    pub artifact_ref: String,
    pub kind: String,
    pub domain: String,
    pub payload: ArtifactPayloadRef,
    pub schema_refs: Vec<String>,
    pub dependency_refs: Vec<String>,
    pub effect_manifest_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactInstall {
    pub artifact_ref: String,
    pub decision: String,
    pub artifact: ArtifactRecord,
    pub identity_receipt_ref: String,
    pub identity_receipt_value: IoValue,
    pub missing_dependencies: Vec<String>,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNamePointer {
    pub pointer_ref: String,
    pub pointer_kind: String,
    pub name: String,
    pub artifact_ref: String,
    pub previous_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub receipt_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameView {
    pub view_ref: String,
    pub view_kind: String,
    pub name: String,
    pub scope: String,
    pub target_kind: String,
    pub target_ref: String,
    pub issuer_ref: String,
    pub previous_view_ref: Option<String>,
    pub tombstone_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameViewUpdate {
    pub view: ArtifactNameView,
    pub pointer: ArtifactNamePointer,
    pub receipt_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameResolution {
    pub resolution_ref: String,
    pub decision: String,
    pub resolved_ref: Option<String>,
    pub candidate_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameUseReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactReceipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub subject_ref: String,
    pub name: Option<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactIdentityReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub artifact_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactDependencyEdge {
    pub edge_ref: String,
    pub source_ref: String,
    pub target_ref: String,
    pub target_kind: String,
    pub relation: String,
    pub required: bool,
    pub scope: String,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}
