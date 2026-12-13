use super::*;

pub(super) type Map<K, V> = std::collections::BTreeMap<K, V>;
pub(super) type IoValue = preserves::IOValue;
pub(super) type MoltenError = molten_node_host::error::Failure;
pub(super) type Path = std::path::Path;
pub(super) type PathBuf = std::path::PathBuf;
pub(super) type Result<T> = molten_node_host::error::Result<T>;

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(super) fn content_ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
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

pub(super) mod fs {
    pub(in super::super) fn read(path: impl AsRef<std::path::Path>) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    #[cfg(test)]
    pub(in super::super) fn create_dir_all(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::create_dir_all(path)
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

pub(super) const STATUS_NAME: &str = "status.json";
pub(super) const SUMMARY_NAME: &str = "summary.txt";
pub(super) const OBJECT_CORPUS_RECEIPT_NAME: &str = "object-corpus-receipt.json";
pub(super) const MAX_SUMMARY_LINES: usize = 20_000;
pub(super) const MAX_INDEX_FINDINGS: usize = 50_000;
pub(super) const MAX_METRIC_ROWS: usize = 128;
pub(super) const MAX_TOP_FILES: usize = 24;
pub(super) const MAX_DIAGNOSTICS: usize = 64;
pub(super) const MAX_SOURCE_SCOPE_CLASSIFICATIONS: usize = 512;
pub(super) const MAX_SOURCE_INVENTORY_PATHS: usize = 20_000;
pub(super) const WORKSPACE_PATH_PREFIX: &str = "<WORKSPACE>/";
pub(super) const SOURCE_PATH_PREFIX: &str = "src/";
pub(super) const TEST_PATH_PREFIX: &str = "tests/";
pub(super) const CARGO_REGISTRY_MARKER: &str = "/.cargo/registry/";
pub(super) const RUSTC_SOURCE_PREFIX: &str = "/rustc/";
pub(super) const MODULE_FILE_COUNT_LINT: &str = "module_file_count";
pub(super) const UNDERSCORE_MODULE_LINT: &str = "underscore_in_module_filename";
pub(super) const CLASS_MOLTEN_OWNED_SOURCE: &str = "molten-owned-source";
pub(super) const CLASS_INTEGRATION_TEST_SOURCE: &str = "integration-test-source";
pub(super) const CLASS_GENERATED_REMAP_SOURCE: &str = "generated-remapped-dependency-source";
pub(super) const CLASS_REGISTRY_RUSTLIB_SOURCE: &str = "registry-rustlib-source";
pub(super) const CLASS_UNKNOWN_SOURCE: &str = "unknown";
pub(super) const DECISION_ACTIONABLE: &str = "actionable";
pub(super) const DECISION_IGNORE_EXTERNAL: &str = "ignored-as-external";
pub(super) const DECISION_BLOCKED: &str = "blocked-pending-tooling";

const _: () = assert!(MAX_SUMMARY_LINES > 0);
const _: () = assert!(MAX_INDEX_FINDINGS >= MAX_SUMMARY_LINES);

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
pub struct PlanInput {
    pub artifacts_dir: PathBuf,
    pub lib_artifacts_dir: Option<PathBuf>,
    pub focused_object_corpus: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub plan_ref: String,
    pub value: IoValue,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ArtifactText {
    pub(super) name: String,
    pub(super) content_ref: String,
    pub(super) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RunArtifacts {
    pub(super) scope: String,
    pub(super) status: ArtifactText,
    pub(super) summary: ArtifactText,
    pub(super) object_corpus: Option<ArtifactText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RunMetrics {
    pub(super) scope: String,
    pub(super) status_ref: String,
    pub(super) summary_ref: String,
    pub(super) object_corpus_ref: Option<String>,
    pub(super) status: StatusArtifact,
    pub(super) by_crate: Vec<MetricEntry>,
    pub(super) by_effect: Vec<MetricEntry>,
    pub(super) by_lint: Vec<MetricEntry>,
    pub(super) top_project_files: Vec<MetricEntry>,
    pub(super) findings: Vec<FindingIndexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectCorpusMetrics {
    pub(super) content_ref: String,
    pub(super) object_set_hash: Option<String>,
    pub(super) object_count: u64,
    pub(super) pure_cache_blocked_count: u64,
    pub(super) source_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MetricEntry {
    pub(super) name: String,
    pub(super) count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FindingIndexEntry {
    pub(super) lint: String,
    pub(super) crate_name: String,
    pub(super) location: String,
    pub(super) file: String,
    pub(super) count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SurfaceDefinition {
    pub(super) name: &'static str,
    pub(super) files: &'static [&'static str],
    pub(super) reason: &'static str,
}

pub(super) struct PlanValueInput<'a> {
    pub(super) workspace: &'a RunMetrics,
    pub(super) lib_metrics: Option<&'a RunMetrics>,
    pub(super) focused_object_corpus: Option<&'a ObjectCorpusMetrics>,
    pub(super) critical_surfaces: &'a [IoValue],
    pub(super) source_scope_classifications: &'a [SourceScopeClassification],
    pub(super) diagnostics: &'a [String],
    pub(super) checks: &'a [(&'static str, &'static str)],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SourceScopeClassification {
    pub(super) lint: String,
    pub(super) crate_name: String,
    pub(super) location: String,
    pub(super) file: String,
    pub(super) count: u64,
    pub(super) classification: &'static str,
    pub(super) decision: &'static str,
    pub(super) evidence: String,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct StatusArtifact {
    pub(super) status: String,
    pub(super) exit_code: i64,
    pub(super) metadata: Metadata,
    pub(super) total_findings: u64,
    pub(super) warning_findings: u64,
    pub(super) error_findings: u64,
    pub(super) autofixable_findings: u64,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct Metadata {
    pub(super) tool_name: String,
    pub(super) tool_version: String,
    pub(super) rustc_version: String,
    pub(super) toolchain: String,
    pub(super) profile_name: String,
    pub(super) profile_hash: String,
    pub(super) config_hash: String,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct ObjectCorpusReceipt {
    pub(super) object_count: Option<u64>,
    pub(super) source_paths: Option<Vec<String>>,
    pub(super) object_set_hash: Option<String>,
    pub(super) pure_cache_blocked_count: Option<u64>,
}

pub fn build_plan(input: &PlanInput) -> Result<Plan> {
    let mut diagnostics = Vec::new();
    let workspace = read_run_artifacts("workspace", &input.artifacts_dir, input.focused_object_corpus.is_none())?;
    let workspace_metrics = run_metrics(&workspace, &mut diagnostics)?;
    let lib_metrics = match input.lib_artifacts_dir.as_ref() {
        Some(path) => Some(run_metrics(&read_run_artifacts("lib-only", path, false)?, &mut diagnostics)?),
        None => None,
    };
    let focused_object_corpus = read_focused_object_corpus(input, &workspace, &mut diagnostics)?;
    let critical_surfaces = surface_inventory_values(&workspace_metrics);
    let source_scope_classifications =
        classify_source_scope_findings(&workspace_metrics, focused_object_corpus.as_ref())?;
    let checks = plan_checks(
        &workspace_metrics,
        lib_metrics.as_ref(),
        focused_object_corpus.as_ref(),
        &source_scope_classifications,
    );
    let value = remediation_plan_value(&PlanValueInput {
        workspace: &workspace_metrics,
        lib_metrics: lib_metrics.as_ref(),
        focused_object_corpus: focused_object_corpus.as_ref(),
        critical_surfaces: &critical_surfaces,
        source_scope_classifications: &source_scope_classifications,
        diagnostics: &diagnostics,
        checks: &checks,
    });
    let plan_ref = canonical_hash(&value)?;
    Ok(Plan {
        plan_ref,
        value,
        diagnostics,
    })
}

pub(super) fn read_run_artifacts(
    scope: &str,
    artifacts_dir: &Path,
    require_object_corpus: bool,
) -> Result<RunArtifacts> {
    let status = read_artifact_text(artifacts_dir.join(STATUS_NAME), STATUS_NAME)?;
    let summary = read_artifact_text(artifacts_dir.join(SUMMARY_NAME), SUMMARY_NAME)?;
    let object_path = artifacts_dir.join(OBJECT_CORPUS_RECEIPT_NAME);
    let object_corpus = if object_path.exists() {
        Some(read_artifact_text(object_path, OBJECT_CORPUS_RECEIPT_NAME)?)
    } else if require_object_corpus {
        return Err(MoltenError::invalid_harness(format!(
            "octet remediation requires {} under {}",
            OBJECT_CORPUS_RECEIPT_NAME,
            artifacts_dir.display()
        )));
    } else {
        None
    };
    Ok(RunArtifacts {
        scope: scope.to_string(),
        status,
        summary,
        object_corpus,
    })
}

pub(super) fn read_artifact_text(path: PathBuf, name: &str) -> Result<ArtifactText> {
    let bytes = fs::read(&path)?;
    let text = String::from_utf8(bytes.clone()).map_err(|error| {
        MoltenError::invalid_harness(format!("octet remediation artifact {name} is not UTF-8: {error}"))
    })?;
    Ok(ArtifactText {
        name: name.to_string(),
        content_ref: bytes_ref(&bytes),
        text,
    })
}
