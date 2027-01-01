pub(in super::super) use redb::ReadableDatabase;
pub(in super::super) use redb::ReadableTable;
pub(in super::super) use redb::ReadableTableMetadata;

pub(in super::super) type BtreeSet<T> = std::collections::BTreeSet<T>;
pub(in super::super) type Database = redb::Database;
pub(in super::super) type IoValue = preserves::IOValue;
pub(in super::super) type MoltenError = crate::failures::Failure;
pub(in super::super) type Path = std::path::Path;
pub(in super::super) type PathBuf = std::path::PathBuf;
pub(in super::super) type Record<T> = preserves::Record<T>;
pub(in super::super) type Result<T> = crate::failures::Result<T>;
pub(in super::super) type TableDefinition<K, V> = redb::TableDefinition<'static, K, V>;
pub(in super::super) type PreservesValue<T> = preserves::Value<T>;

pub(in super::super) const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = crate::blocks::DEFAULT_FIXED_V1_CHUNK_SIZE;
pub(in super::super) const EVAL_CACHE_KEY_SCHEMA: &str = crate::codec::EVAL_CACHE_KEY_SCHEMA;
pub(in super::super) const EVAL_CACHE_RECEIPT_SCHEMA: &str = crate::codec::EVAL_CACHE_RECEIPT_SCHEMA;
pub(in super::super) const EVAL_CACHE_VALUE_SCHEMA: &str = crate::codec::EVAL_CACHE_VALUE_SCHEMA;

pub(in super::super) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    crate::codec::canonical_bytes(value)
}

pub(in super::super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(in super::super) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    crate::codec::parse_canonical_bytes(bytes)
}

pub(in super::super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(in super::super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(in super::super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(in super::super) fn u64_value(value: u64) -> IoValue {
    crate::codec::u64_value(value)
}

pub(in super::super) fn validate_content_ref(value: &str) -> Result<()> {
    crate::codec::validate_content_ref(value)
}

pub(in super::super) fn value_to_iovalue(value: &PreservesValue<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

pub const INLINE_OUTPUT_LIMIT: usize = 4096;

pub(in super::super) const MAX_EVAL_CACHE_SCAN_ENTRIES: usize = 100_000;
pub(in super::super) const CACHE_HIT_VALIDITY_DIAGNOSTIC_CAPACITY: usize = 8;
const _: () = assert!(MAX_EVAL_CACHE_SCAN_ENTRIES > 0);

pub const TIER_PURE: &str = "pure";
pub const TIER_SIMULATED: &str = "simulated";
pub const TIER_POLICY_CURRENT: &str = "policy-current";
pub const TIER_PRODUCTION_TRACE_ONLY: &str = "production-effectful-trace-only";

pub const STATUS_PASS: &str = "pass";
pub const STATUS_DENY: &str = "deny";
pub const STATUS_ERROR: &str = "error";
pub const STATUS_TRACE_ONLY: &str = "trace-only";

pub(in super::super) const INDEX_FILE: &str = "eval-cache.redb";
pub(in super::super) const INDEX_KEYS: TableDefinition<&str, &[u8]> = TableDefinition::new("eval_cache_keys_v1");
pub(in super::super) const INDEX_VALUES: TableDefinition<&str, &[u8]> = TableDefinition::new("eval_cache_values_v1");
pub(in super::super) const INDEX_OUTPUTS: TableDefinition<&str, &[u8]> = TableDefinition::new("eval_cache_outputs_v1");
pub(in super::super) const INDEX_TOMBSTONES: TableDefinition<&str, &str> =
    TableDefinition::new("eval_cache_tombstones_v1");
pub(in super::super) const INDEX_OPERATION: TableDefinition<&str, &str> =
    TableDefinition::new("eval_cache_operation_v1");
pub(in super::super) const INDEX_DEPENDENCY: TableDefinition<&str, &str> =
    TableDefinition::new("eval_cache_dependency_v1");
pub(in super::super) const INDEX_POLICY: TableDefinition<&str, &str> = TableDefinition::new("eval_cache_policy_v1");
pub(in super::super) const INDEX_CAPABILITY: TableDefinition<&str, &str> =
    TableDefinition::new("eval_cache_capability_v1");
pub(in super::super) const INDEX_REVOCATION: TableDefinition<&str, &str> =
    TableDefinition::new("eval_cache_revocation_v1");
pub(in super::super) const INDEX_EVIDENCE: TableDefinition<&str, &str> = TableDefinition::new("eval_cache_evidence_v1");
pub(in super::super) const INDEX_STATUS: TableDefinition<&str, &str> = TableDefinition::new("eval_cache_status_v1");
pub(in super::super) const INDEX_TIER: TableDefinition<&str, &str> = TableDefinition::new("eval_cache_tier_v1");
pub(in super::super) const INDEX_RECEIPTS: TableDefinition<&str, &[u8]> =
    TableDefinition::new("eval_cache_receipts_v1");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyInput {
    pub operation: String,
    pub version: String,
    pub input_ref: String,
    pub artifact_refs: Vec<String>,
    pub input_refs: Vec<String>,
    pub dependency_closure_hash: String,
    pub dependency_refs: Vec<String>,
    pub schema_refs: Vec<String>,
    pub handler_profile_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub policy_export_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_manifest_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub retention_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub tool_ref: String,
    pub tool_version: String,
    pub assumption_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub key_ref: String,
    pub operation: String,
    pub version: String,
    pub input_ref: String,
    pub artifact_refs: Vec<String>,
    pub input_refs: Vec<String>,
    pub dependency_closure_hash: String,
    pub dependency_refs: Vec<String>,
    pub schema_refs: Vec<String>,
    pub handler_profile_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub policy_export_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_manifest_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub retention_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub tool_ref: String,
    pub tool_version: String,
    pub assumption_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OutputRef {
    None,
    Inline {
        output_ref: String,
        length: u64,
    },
    ContentRef {
        manifest_ref: String,
        output_ref: String,
        length: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueInput {
    pub tier: String,
    pub status: String,
    pub output: Option<IoValue>,
    pub dependency_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    pub value_ref: String,
    pub key_ref: String,
    pub tier: String,
    pub status: String,
    pub output: OutputRef,
    pub dependency_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Put {
    pub key: Key,
    pub value: Value,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Get {
    pub key: Key,
    pub value: Value,
    pub output: Option<IoValue>,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetInput {
    pub current_policy_refs: Vec<String>,
    pub current_policy_export_refs: Vec<String>,
    pub current_capability_refs: Vec<String>,
    pub current_revocation_refs: Vec<String>,
    pub current_resource_refs: Vec<String>,
    pub current_handler_profile_ref: Option<String>,
    pub current_provenance_refs: Vec<String>,
    pub current_source_gate_refs: Vec<String>,
    pub current_retention_refs: Vec<String>,
    pub current_evidence_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub semantic: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct CacheHitValidityInput<'a> {
    pub key: &'a Key,
    pub value: &'a Value,
    pub current_policy_refs: &'a [String],
    pub current_policy_export_refs: &'a [String],
    pub current_capability_refs: &'a [String],
    pub current_revocation_refs: &'a [String],
    pub current_resource_refs: &'a [String],
    pub current_handler_profile_ref: Option<&'a str>,
    pub current_provenance_refs: &'a [String],
    pub current_source_gate_refs: &'a [String],
    pub current_retention_refs: &'a [String],
    pub current_evidence_refs: &'a [String],
    pub compatibility_refs: &'a [String],
    pub requested_dependency_refs: &'a [String],
    pub expected_output_ref: Option<&'a str>,
    pub semantic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheHitValidityDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
}

impl Default for GetInput {
    fn default() -> Self {
        Self {
            current_policy_refs: Vec::new(),
            current_policy_export_refs: Vec::new(),
            current_capability_refs: Vec::new(),
            current_revocation_refs: Vec::new(),
            current_resource_refs: Vec::new(),
            current_handler_profile_ref: None,
            current_provenance_refs: Vec::new(),
            current_source_gate_refs: Vec::new(),
            current_retention_refs: Vec::new(),
            current_evidence_refs: Vec::new(),
            compatibility_refs: Vec::new(),
            semantic: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub key_ref: Option<String>,
    pub value_ref: Option<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub keys: usize,
    pub values: usize,
    pub tombstones: usize,
    pub receipts: usize,
    pub pure: usize,
    pub simulated: usize,
    pub policy_current: usize,
    pub trace_only_tier: usize,
    pub pass: usize,
    pub deny: usize,
    pub error: usize,
    pub trace_only_status: usize,
}
