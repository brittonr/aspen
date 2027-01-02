//! Root integration test for `crate::remediator` verifying ledger artifact-kind classification.
//! Pure remediation planning and source-scope classification tests live in
//! `molten-runtime-policy-shell`.

#![cfg(test)]

type IoValue = preserves::IOValue;
type Path = std::path::Path;
type PathBuf = std::path::PathBuf;
type Result<T> = crate::failures::Result<T>;

const STATUS_NAME: &str = "status.json";
const SUMMARY_NAME: &str = "summary.txt";
const OBJECT_CORPUS_RECEIPT_NAME: &str = "object-corpus-receipt.json";

fn artifact_kind(value: &IoValue) -> &'static str {
    crate::journal::artifact_kind(value)
}

fn to_text(value: &IoValue) -> Result<String> {
    crate::codec::to_text(value)
}

#[test]
fn remediation_plan_captures_workspace_and_lib_metrics() {
    let workspace = temp_dir("workspace-lib-metrics-workspace");
    let lib = temp_dir("workspace-lib-metrics-lib");
    write_artifacts(&workspace, ArtifactFixture {
        status: status_json(2),
        summary: summary_text(),
        object_corpus: object_corpus_json(),
    })
    .expect("write workspace");
    write_artifacts(&lib, ArtifactFixture {
        status: status_json(2),
        summary: summary_text(),
        object_corpus: object_corpus_json(),
    })
    .expect("write lib");

    let plan = crate::remediator::build_plan(&crate::remediator::PlanInput {
        artifacts_dir: workspace,
        lib_artifacts_dir: Some(lib),
        focused_object_corpus: None,
    })
    .expect("build remediation plan");

    let text = to_text(&plan.value).expect("render plan");
    crate::codec::validate_content_ref(&plan.plan_ref).expect("plan ref is canonical");
    assert!(text.contains("octet-remediation-plan-v1"));
    assert!(text.contains("source-gate-and-admission"));
    assert!(text.contains("critical-deny-classes"));
    assert_eq!(artifact_kind(&plan.value), "octet-remediation-plan");
}

fn temp_dir(name: &str) -> PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    let path = std::env::temp_dir().join(format!("molten-octet-remediation-{name}-{}", std::process::id()));
    let remove_error = match std::fs::remove_dir_all(&path) {
        Ok(()) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => Some(error.to_string()),
    };
    assert!(remove_error.is_none(), "remove temp dir before test: {remove_error:?}");
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}

struct ArtifactFixture {
    status: String,
    summary: &'static str,
    object_corpus: &'static str,
}

fn write_artifacts(dir: &Path, fixture: ArtifactFixture) -> Result<()> {
    std::fs::write(dir.join(STATUS_NAME), fixture.status)?;
    std::fs::write(dir.join(SUMMARY_NAME), fixture.summary)?;
    std::fs::write(dir.join(OBJECT_CORPUS_RECEIPT_NAME), fixture.object_corpus)?;
    Ok(())
}

fn status_json(total_findings: u64) -> String {
    format!(
        r#"{{"status":"warning-only","exit_code":0,"output_format":"human","metadata":{{"tool_name":"cargo-octet","tool_version":"0.1.0","rustc_version":"rustc test","toolchain":"nightly-test","profile_name":"workspace-metadata","profile_hash":"b3:profile","config_hash":"b3:config"}},"total_findings":{total_findings},"warning_findings":{total_findings},"error_findings":0,"autofixable_findings":0}}"#
    )
}

fn summary_text() -> &'static str {
    r#"--- octet summary ---
Status: warning-only
Findings: 2
Warnings: 2
Errors: 0
Autofixable: 0

By crate:
  molten             2

By effect:
  failure            1
  resource           1

By lint:
  no_unwrap          1
  unbounded_collection_growth 1

Index:
  F1     no_unwrap                     molten  src/node/runtime.rs:230
  F2     unbounded_collection_growth   molten  src/job/dag.rs:1753
"#
}

fn object_corpus_json() -> &'static str {
    r#"{"object_count":2,"source_paths":["src/job/dag.rs","src/main.rs","src/node/runtime.rs"],"object_set_hash":"b3:objects","pure_cache_blocked_count":2}"#
}
