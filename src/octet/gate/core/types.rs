use super::*;

pub(super) type IoValue = preserves::IOValue;

pub(super) type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
pub(super) type Path = std::path::Path;
pub(super) type PathBuf = std::path::PathBuf;
pub(super) type Value<T> = preserves::Value<T>;
pub(super) type MoltenError = crate::error::Failure;
pub(super) type Result<T> = crate::error::Result<T>;

pub(super) mod fs {
    #[cfg(test)]
    pub(in super::super) fn create_dir_all(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::create_dir_all(path)
    }

    pub(in super::super) fn read(path: impl AsRef<std::path::Path>) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    #[cfg(test)]
    pub(in super::super) fn remove_dir_all(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::remove_dir_all(path)
    }

    #[cfg(test)]
    pub(in super::super) fn write(
        path: impl AsRef<std::path::Path>,
        contents: impl AsRef<[u8]>,
    ) -> std::io::Result<()> {
        std::fs::write(path, contents)
    }
}

pub(super) const OCTET_GATE_RECEIPT_SCHEMA: &str = crate::preserves_rail::OCTET_GATE_RECEIPT_SCHEMA;
pub(super) const OCTET_REVIEW_MANIFEST_SCHEMA: &str = crate::preserves_rail::OCTET_REVIEW_MANIFEST_SCHEMA;
pub(super) const OCTET_WARNING_BASELINE_SCHEMA: &str = crate::preserves_rail::OCTET_WARNING_BASELINE_SCHEMA;

pub(super) fn bool_value(value: bool) -> IoValue {
    crate::preserves_rail::bool_value(value)
}

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

pub(super) fn content_ref_from_bytes(bytes: &[u8]) -> String {
    crate::preserves_rail::content_ref_from_bytes(bytes)
}

pub(super) fn content_ref_hex(value: &str) -> Result<&str> {
    crate::preserves_rail::content_ref_hex(value)
}

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

pub(super) fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

pub(super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

pub(super) const STRICT_PROFILE: &str = "strict-ci";
pub(super) const QUARANTINE_PROFILE: &str = "quarantine-ci";
pub(super) const OBJECT_CORPUS_RECEIPT_NAME: &str = "object-corpus-receipt.json";
pub(super) const COMMAND_NAME: &str = "command.txt";
pub(super) const STATUS_NAME: &str = "status.json";
pub(super) const SUMMARY_NAME: &str = "summary.txt";
pub(super) const OCTET_OBJECT_CORPUS_SCHEMA: &str = "octet.function-object-corpus-receipt.v1";
pub(super) const BLAKE3_REF_PREFIX: &str = "blake3:";
pub(super) const B3_REF_PREFIX: &str = "b3:";
pub(super) const BLAKE3_HEX_LENGTH: usize = 64;
pub(super) const MAX_DIAGNOSTICS: usize = 64;
pub(super) const MAX_OCTET_ARTIFACT_VALUES: usize = 8;
pub(super) const MAX_OCTET_IMPORTED_REFS: usize = MAX_OCTET_ARTIFACT_VALUES;
pub(super) const MAX_OCTET_SUMMARY_LINTS: usize = 128;
pub(super) const MAX_OCTET_COMMAND_TOKENS: usize = 256;
pub(super) const MAX_OCTET_FINDING_ENTRIES: usize = 100_000;
pub(super) const MAX_OCTET_STRING_SEQUENCE: usize = 100_000;
pub(super) const SUPPORTED_OCTET_TOOL_VERSION: &str = "0.1.0";
pub(super) const RUST_SOURCE_EXTENSION: &str = ".rs";
pub(super) const SOURCE_SCOPE_OBJECT_CORPUS_CHECK: &str = "object-corpus-source-scope";

const _: () = assert!(MAX_OCTET_IMPORTED_REFS <= MAX_OCTET_ARTIFACT_VALUES);
const _: () = assert!(MAX_OCTET_SUMMARY_LINTS > 0);
const _: () = assert!(MAX_OCTET_COMMAND_TOKENS > 0);
pub(super) const REQUIRED_OBJECT_CORPUS_SOURCE_PATHS: &[&str] =
    &["src/job/dag.rs", "src/main.rs", "src/node/runtime.rs"];
pub(super) const SOURCE_GATE_SOURCE_SCOPE_PATHS: &[&str] = &[
    "src/job/dag.rs",
    "src/main.rs",
    "src/node/daemon.rs",
    "src/node/runtime.rs",
    "src/octet/gate.rs",
    "src/upgrades/mod.rs",
];
pub(super) const DEFAULT_GATE_COMMAND: &str = "cargo octet check --artifact-dir target/octet";
pub(super) const SOURCE_GATE_CONSUMERS: &[&str] = &[
    "node-startup",
    "job-remote-admission",
    "upgrade-plan",
    "node-control-gate",
    "release-promotion",
];

pub(super) const CRITICAL_LINTS: &[&str] = &[
    "no_panic",
    "no_unwrap",
    "ambient_clock",
    "unbounded_loop",
    "unbounded_collection_growth",
    "secret_rendering",
    "harness_backdoor",
    "authority_typing",
    "adapter_boundary_gate",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetGateInput {
    pub artifacts_dir: PathBuf,
    pub profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetGateEvaluation {
    pub decision: String,
    pub receipt_ref: String,
    pub receipt_value: IoValue,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetWarningBaselineInput {
    pub artifacts_dir: PathBuf,
    pub created_at: String,
    pub expires_at: String,
    pub target_next: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetWarningBaselineArtifact {
    pub baseline_ref: String,
    pub baseline_value: IoValue,
    pub finding_count: u64,
    pub critical_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetBaselineCheckInput {
    pub artifacts_dir: PathBuf,
    pub baseline_value: IoValue,
    pub profile: String,
    pub as_of: String,
    pub review_values: Vec<IoValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetBaselineEvaluation {
    pub decision: String,
    pub receipt_ref: String,
    pub receipt_value: IoValue,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetReviewManifestInput {
    pub profile: String,
    pub expires_at: String,
    pub finding_keys: Vec<String>,
    pub rationale: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetReviewManifestArtifact {
    pub review_ref: String,
    pub review_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetArtifactLedgerInput {
    pub artifacts_dir: PathBuf,
    pub ledger_root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetArtifactLedgerImport {
    pub decision: String,
    pub imported_refs: Vec<String>,
    pub receipt_ref: String,
    pub receipt_value: IoValue,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetSourceGateValidationInput {
    pub consumer: String,
    pub subject_ref: String,
    pub receipt_value: Option<IoValue>,
    pub source_scope: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctetSourceGateValidation {
    pub decision: String,
    pub requirement_ref: String,
    pub validation_ref: String,
    pub gate_receipt_ref: Option<String>,
    pub value: IoValue,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedOctetGateReceipt {
    pub(super) receipt_ref: String,
    pub(super) decision: String,
    pub(super) policy_ref: String,
    pub(super) command_ref: Option<String>,
    pub(super) status_ref: Option<String>,
    pub(super) summary_ref: Option<String>,
    pub(super) findings_ref: Option<String>,
    pub(super) object_corpus_ref: Option<String>,
    pub(super) fingerprint_ref: Option<String>,
    pub(super) config_hash: Option<String>,
    pub(super) profile_hash: Option<String>,
    pub(super) toolchain: Option<String>,
    pub(super) counts: FindingCounts,
    pub(super) diagnostics: Vec<String>,
    pub(super) checks: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ValidationRefs {
    pub(super) counts: FindingCounts,
    pub(super) receipt_ref: Option<String>,
    pub(super) policy_ref: Option<String>,
    pub(super) status_ref: Option<String>,
    pub(super) summary_ref: Option<String>,
    pub(super) findings_ref: Option<String>,
    pub(super) object_corpus_ref: Option<String>,
    pub(super) fingerprint_ref: Option<String>,
}

pub(super) struct ReceiptCheckInput<'a> {
    pub(super) parsed: Option<&'a ParsedOctetGateReceipt>,
    pub(super) expected: Option<&'a ExpectedMetadata>,
    pub(super) source_scope: &'a [String],
}

pub(super) struct SourceSetup {
    pub(super) source_scope: Vec<String>,
    pub(super) expected: Option<ExpectedMetadata>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Check {
    pub(super) name: &'static str,
    pub(super) status: &'static str,
}
