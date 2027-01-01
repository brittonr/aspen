mod aliases;
mod inputs;
mod records;

pub(crate) use self::aliases::*;
pub use self::inputs::*;
pub use self::records::*;
use super::*;

pub(super) const MAX_TYPED_STORAGE_RECEIPTS: usize = 100_000;
const _: () = assert!(MAX_TYPED_STORAGE_RECEIPTS > 0);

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
pub(super) struct EffectEvidence {
    pub(super) manifest_ref: String,
    pub(super) handler_binding_ref: String,
    pub(super) handle_ref: String,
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
