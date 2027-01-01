use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactInstallInput {
    pub kind: String,
    pub payload: IoValue,
    pub schema_refs: Vec<String>,
    pub dependency_refs: Vec<String>,
    pub effect_manifest_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub installer_ref: String,
    pub capability_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ArtifactValueInput<'a> {
    pub kind: &'a str,
    pub payload: &'a ArtifactPayloadRef,
    pub schema_refs: &'a [String],
    pub dependency_refs: &'a [String],
    pub effect_manifest_ref: Option<&'a str>,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct SetNamePointerInput<'a> {
    pub pointer_kind: &'a str,
    pub name: &'a str,
    pub artifact_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameViewInput {
    pub view_kind: String,
    pub name: String,
    pub scope: String,
    pub target_kind: String,
    pub target_ref: String,
    pub issuer_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub tombstone_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameResolutionInput {
    pub view_kind: String,
    pub name: String,
    pub scope: Option<String>,
    pub candidate_views: Vec<ArtifactNameView>,
    pub stale_view_refs: Vec<String>,
    pub normative_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactNameUseInput {
    pub operation: String,
    pub name: Option<String>,
    pub exact_artifact_ref: Option<String>,
    pub resolution_receipt_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub capability_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ArtifactIdentityInput<'a> {
    pub kind: &'a str,
    pub identity_domain: &'a str,
    pub canonical_payload_ref: &'a str,
    pub canonicalizer: &'a str,
    pub artifact_ref: Option<&'a str>,
    pub schema_refs: &'a [String],
    pub dependency_summary_refs: &'a [String],
    pub effect_manifest_ref: Option<&'a str>,
    pub policy_refs: &'a [String],
    pub provenance_refs: &'a [String],
    pub hash_algorithm: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactImpactQueryInput {
    pub subject_ref: String,
    pub relation_filters: Vec<String>,
    pub include_transitive: bool,
    pub hidden_refs: Vec<String>,
}
