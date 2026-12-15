pub(super) use redb::ReadableDatabase;
pub(super) use redb::ReadableTable;

use super::*;

pub(super) type Database = redb::Database;
pub(super) type IoValue = preserves::IOValue;
pub(super) type MoltenError = molten_node_host::error::Failure;
pub(super) type Path = std::path::Path;
pub(super) type Result<T> = molten_node_host::error::Result<T>;
pub(super) type Value<T> = preserves::Value<T>;

pub(super) const ADAPTER_KIND_STORAGE: &str = molten_actions::ADAPTER_KIND_STORAGE;
pub(super) type EffectScope = molten_actions::EffectScope;

pub(super) fn effect_handle_value(input: &molten_actions::EffectHandleInput) -> Result<IoValue> {
    molten_actions::effect_handle_value(input)
}

pub(super) fn handler_binding_value(input: &molten_actions::HandlerBindingInput) -> Result<IoValue> {
    molten_actions::handler_binding_value(input)
}

pub(super) fn validate_handle_for_request(
    handler_value: &IoValue,
    handle_value: &IoValue,
    request: &molten_actions::EffectHandleRequest<'_>,
) -> Result<molten_actions::EffectHandleValidation> {
    molten_actions::validate_handle_for_request(handler_value, handle_value, request)
}

pub(super) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    molten_preserves_shell::canonical_bytes(value)
}

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(super) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    molten_preserves_shell::parse_canonical_bytes(bytes)
}

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

pub(super) fn u64_value(value: u64) -> IoValue {
    molten_preserves_shell::u64_value(value)
}

pub(super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    molten_preserves_shell::value_to_iovalue(value)
}

pub const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = 64 * 1024;
const _: () = assert!(DEFAULT_FIXED_V1_CHUNK_SIZE > 0);

pub const INLINE_VALUE_LIMIT: usize = 4096;

pub(super) const MAX_TYPED_STORAGE_RECEIPTS: usize = 100_000;
const _: () = assert!(MAX_TYPED_STORAGE_RECEIPTS > 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellChunkPut {
    pub manifest_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellChunkRead {
    pub bytes: Vec<u8>,
}

/// Port seam decoupling large typed-storage cell payloads from the root `blocks` chunk store.
pub trait CellChunkStore {
    fn put_bytes(&self, chunk_root: &Path, object_kind: &str, bytes: &[u8], chunk_size: u64) -> Result<CellChunkPut>;

    fn read_object(&self, chunk_root: &Path, manifest_ref: &str) -> Result<CellChunkRead>;
}

pub(super) const TYPED_STORAGE_REF_FIELD_COUNT: usize = 19;
pub(super) const TYPED_STORAGE_REF_SCHEMA_IDENTITY_FIELD_INDEX: usize = 12;
pub(super) const TYPED_STORAGE_REF_CONSUMERS_FIELD_INDEX: usize = 13;
pub(super) const TYPED_STORAGE_REF_HANDLER_PROFILE_FIELD_INDEX: usize = 14;
pub(super) const TYPED_STORAGE_REF_CAPABILITIES_FIELD_INDEX: usize = 15;
pub(super) const TYPED_STORAGE_REF_RETENTION_FIELD_INDEX: usize = 16;
pub(super) const TYPED_STORAGE_REF_PROVENANCE_FIELD_INDEX: usize = 17;
pub(super) const TYPED_STORAGE_REF_DECODER_ARTIFACTS_FIELD_INDEX: usize = 18;
pub(super) const MIGRATION_RECIPE_FIELD_COUNT: usize = 15;
pub(super) const TYPED_STORAGE_RECEIPT_FIELD_COUNT: usize = 9;
pub(super) const STORAGE_HANDLER_PROFILE_REDB: &str = "typed-storage-redb";
pub(super) const SCHEMA_IDENTITY_MODE_INFERRED_PRESERVES_CLASS: &str = "inferred-preserves-value-class";
pub(super) const MIGRATION_RECIPE_NAMESPACE: &str = "migration";
pub(super) const MIGRATION_OPERATION: &str = "migrate";
pub(super) const STORAGE_READ_COMPATIBILITY_OPERATION: &str = "typed-storage-read";
pub(super) const MIGRATION_PHASE_PREFLIGHT: &str = "preflight";
pub(super) const MIGRATION_PHASE_EXECUTION: &str = "execution";
pub(super) const MIGRATION_PHASE_OUTPUT_VALIDATION: &str = "output-validation";
pub(super) const MIGRATION_PHASE_LINEAGE: &str = "lineage";
pub(super) const FORBIDDEN_EXECUTABLE_AUTHORITY_MARKERS: &[&str] = &[
    "<serialized-function",
    "<closure",
    "<mutable-name",
    "<raw-decoder-claim",
];

pub(super) const INDEX_FILE: &str = "typed-storage.redb";
pub(super) const INDEX_RECORDS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("typed_storage_records_v1");
pub(super) const INDEX_REFS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("typed_storage_refs_v1");
pub(super) const INDEX_INLINE_VALUES: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("typed_storage_inline_values_v1");
pub(super) const INDEX_RECEIPTS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("typed_storage_receipts_v1");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission {
    pub actor_ref: String,
    pub capability_ref: String,
    pub policy_ref: String,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

impl Admission {
    pub fn local_fixture(label: &str) -> Self {
        Self {
            actor_ref: local_ref("storage-actor", label),
            capability_ref: local_ref("storage-capability", label),
            policy_ref: local_ref("storage-policy", label),
            resource_refs: vec![local_ref("storage-resource", label)],
            evidence_refs: vec![local_ref("storage-evidence", label)],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutInput {
    pub namespace: String,
    pub key: String,
    pub schema_ref: Option<String>,
    pub value: IoValue,
    pub producer_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub admission: Admission,
}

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
pub struct MigrationRecipeInput {
    pub source_schema_ref: String,
    pub target_schema_ref: String,
    pub transformer_ref: String,
    pub transformer_kind: String,
    pub mode: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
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
pub enum Payload {
    Inline { length: u64 },
    ContentRef { manifest_ref: String, length: u64 },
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EffectEvidence {
    pub(super) manifest_ref: String,
    pub(super) handler_binding_ref: String,
    pub(super) handle_ref: String,
}

pub struct SchemaCompatibilityGetInput<'a> {
    pub root: &'a Path,
    pub namespace: &'a str,
    pub key: &'a str,
    pub expected_schema_ref: &'a str,
    pub schema_compatibility_value: &'a IoValue,
    pub admission: &'a Admission,
}

pub struct MigrationGetInput<'a> {
    pub root: &'a Path,
    pub namespace: &'a str,
    pub key: &'a str,
    pub expected_schema_ref: &'a str,
    pub migration_recipe_value: &'a IoValue,
    pub admission: &'a Admission,
}

pub(super) struct GetValueInnerInput<'a> {
    pub(super) root: &'a Path,
    pub(super) namespace: &'a str,
    pub(super) key: &'a str,
    pub(super) expected_schema_ref: Option<&'a str>,
    pub(super) admission: &'a Admission,
    pub(super) migration_receipt_value: Option<&'a IoValue>,
    pub(super) schema_compatibility_value: Option<&'a IoValue>,
    pub(super) chunk_store: &'a dyn CellChunkStore,
}

pub(super) struct EffectEvidenceInput<'a> {
    pub(super) operation: &'a str,
    pub(super) namespace: &'a str,
    pub(super) key: &'a str,
    pub(super) schema_ref: &'a str,
    pub(super) producer_ref: &'a str,
    pub(super) admission: &'a Admission,
    pub(super) remote_use: bool,
}
