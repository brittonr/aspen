mod base;
mod outputs;
mod requests;

pub(in super::super) use redb::ReadableDatabase;
pub(in super::super) use redb::ReadableTable;

pub use self::base::*;
pub use self::outputs::*;
pub use self::requests::*;

pub(in super::super) type LocalStorePath = molten_local_materialization::local_store::Locator;
pub(in super::super) type Path = std::path::Path;
pub(in super::super) type IoValue = preserves::IOValue;
pub(in super::super) type Failure = molten_node_host::error::Failure;
pub(in super::super) type Result<T> = molten_node_host::error::Result<T>;

pub(in super::super) type TableDef<'a, K, V> = redb::TableDefinition<'a, K, V>;
pub(in super::super) type RailValue = preserves::Value<IoValue>;

pub(in super::super) const MAX_ARTIFACT_REF_LIST: usize = 4096;
pub(in super::super) const MAX_ARTIFACT_RECORDS: usize = 100_000;
pub(in super::super) const MAX_ARTIFACT_POINTERS: usize = 100_000;
pub(in super::super) const MAX_ARTIFACT_RECEIPTS: usize = 100_000;
pub(in super::super) const MAX_ARTIFACT_DIAGNOSTICS: usize = 256;
pub(in super::super) const MAX_ARTIFACT_CHECKS: usize = 64;
pub(in super::super) const RELEASE_SNAPSHOT_RECORD_ARITY: usize = 16;
pub(in super::super) const RAW_SOURCE_CANONICALIZER: &str = "raw-source-text";
pub(in super::super) const RENDERED_LOG_CANONICALIZER: &str = "rendered-log";
pub(in super::super) const PRESERVES_VALUE_CANONICALIZER: &str = "preserves-canonical-value-v1";
pub(in super::super) const SUPPORTED_ARTIFACT_KINDS: &[&str] = &[
    "artifact",
    "authority-context",
    "doc",
    "job-dag",
    "module",
    "nickel",
    "node-control-artifact",
    "octet-evidence",
    "octet-gate-receipt",
    "operator-artifact",
    "plugin-executor",
    "preserves-schema",
    "receipt",
    RELEASE_SNAPSHOT_ARTIFACT_KIND,
    "schema",
    "schema-identity",
    "stage",
    "steel",
    "transcript",
    "transcript-example",
    "transcript-run-receipt",
    "trellis",
    "upgrade-receipt",
    "wasm",
];

const _: () = assert!(INLINE_PAYLOAD_LIMIT <= 1_048_576);
const _: () = assert!(MAX_ARTIFACT_REF_LIST <= 100_000);
const _: () = assert!(MAX_ARTIFACT_RECORDS <= 1_000_000);
const _: () = assert!(MAX_ARTIFACT_POINTERS <= 1_000_000);
const _: () = assert!(MAX_ARTIFACT_RECEIPTS <= 1_000_000);
const _: () = assert!(MAX_ARTIFACT_DIAGNOSTICS <= 10_000);
const _: () = assert!(MAX_ARTIFACT_CHECKS <= 1_000);
const _: () = assert!(RELEASE_SNAPSHOT_RECORD_ARITY <= MAX_ARTIFACT_CHECKS);

pub(in super::super) const INDEX_FILE: &str = "artifact-registry.redb";
pub(in super::super) const INDEX_ARTIFACTS: TableDef<&str, &[u8]> = TableDef::new("artifact_registry_artifacts_v1");
pub(in super::super) const INDEX_PAYLOADS: TableDef<&str, &[u8]> = TableDef::new("artifact_registry_payloads_v1");
pub(in super::super) const INDEX_NAMES: TableDef<&str, &[u8]> = TableDef::new("artifact_registry_names_v1");
pub(in super::super) const INDEX_DEPS: TableDef<&str, &[u8]> = TableDef::new("artifact_registry_dependencies_v1");
pub(in super::super) const INDEX_REVERSE: TableDef<&str, &[u8]> =
    TableDef::new("artifact_registry_reverse_dependencies_v1");
pub(in super::super) const INDEX_KIND: TableDef<&str, &str> = TableDef::new("artifact_registry_kind_v1");
pub(in super::super) const INDEX_SCHEMA: TableDef<&str, &str> = TableDef::new("artifact_registry_schema_v1");
pub(in super::super) const INDEX_EFFECT: TableDef<&str, &str> = TableDef::new("artifact_registry_effect_v1");
pub(in super::super) const INDEX_POLICY: TableDef<&str, &str> = TableDef::new("artifact_registry_policy_v1");
pub(in super::super) const INDEX_EVIDENCE: TableDef<&str, &str> = TableDef::new("artifact_registry_evidence_v1");
pub(in super::super) const INDEX_RECEIPTS: TableDef<&str, &[u8]> = TableDef::new("artifact_registry_receipts_v1");
