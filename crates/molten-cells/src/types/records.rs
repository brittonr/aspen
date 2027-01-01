use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Put {
    pub storage_ref: String,
    pub typed_ref_value: IoValue,
    pub schema_ref: String,
    pub value_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Get {
    pub storage_ref: String,
    pub typed_ref: EntryRef,
    pub value: IoValue,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verify {
    pub storage_ref: String,
    pub typed_ref: EntryRef,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrate {
    pub old_storage_ref: String,
    pub new_storage_ref: String,
    pub old_value_ref: String,
    pub new_value_ref: String,
    pub recipe_ref: String,
    pub typed_ref_value: IoValue,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationRecipe {
    pub recipe_ref: String,
    pub source_schema_ref: String,
    pub target_schema_ref: String,
    pub transformer_ref: String,
    pub transformer_kind: String,
    pub mode: String,
    pub effect_manifest_ref: String,
    pub handler_profile: String,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub test_evidence_refs: Vec<String>,
    pub rollback_ref: String,
    pub lineage_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub storage_ref: Option<String>,
    pub namespace: Option<String>,
    pub key: Option<String>,
    pub schema_ref: Option<String>,
    pub value_ref: Option<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Payload {
    Inline { length_bytes: u64 },
    ContentRef { manifest_ref: String, length_bytes: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRef {
    pub storage_ref: String,
    pub namespace: String,
    pub key: String,
    pub schema_ref: String,
    pub schema_identity_mode: String,
    pub value_ref: String,
    pub payload: Payload,
    pub producer_ref: String,
    pub consumer_refs: Vec<String>,
    pub handler_profile: String,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub retention_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub decoder_artifact_refs: Vec<String>,
    pub revision: u64,
    pub actor_ref: String,
    pub capability_ref: String,
    pub effect_handle_ref: String,
    pub checks: Vec<String>,
    pub value: IoValue,
}
