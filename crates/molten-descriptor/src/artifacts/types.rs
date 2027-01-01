use crate::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityInput {
    pub mode: String,
    pub schema_ref: String,
    pub shape: IoValue,
    pub brand_ref: Option<String>,
    pub metadata_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub identity_ref: String,
    pub mode: String,
    pub schema_ref: String,
    pub normalized_shape_ref: String,
    pub structural_fingerprint: String,
    pub brand_ref: Option<String>,
    pub metadata_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasInput {
    pub from_schema_ref: String,
    pub to_schema_ref: String,
    pub scope: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    pub alias_ref: String,
    pub from_schema_ref: String,
    pub to_schema_ref: String,
    pub scope: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityInput {
    pub expected: Identity,
    pub actual: Identity,
    pub alias: Option<Alias>,
    pub migration_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub deny_by_policy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compatibility {
    pub compatibility_ref: String,
    pub decision: String,
    pub expected_identity_ref: String,
    pub expected_schema_ref: String,
    pub actual_identity_ref: String,
    pub actual_schema_ref: String,
    pub alias_ref: Option<String>,
    pub migration_ref: Option<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityReceipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub compatibility_ref: String,
    pub value: IoValue,
}
