use super::*;

fn to_text(value: &IoValue) -> Result<String> {
    molten_preserves_shell::to_text(value)
}

#[test]
fn remediation_plan_reports_status_index_mismatch() {
    let workspace = temp_dir("status-index-mismatch-workspace");
    write_artifacts(&workspace, ArtifactFixture {
        status: status_json(3),
        summary: summary_text(),
        object_corpus: object_corpus_json(),
    })
    .expect("write workspace");

    let plan = build_plan(&PlanInput {
        artifacts_dir: workspace.clone(),
        lib_artifacts_dir: None,
        focused_object_corpus: None,
    })
    .expect("build remediation plan");

    assert!(plan.diagnostics.iter().any(|diagnostic| diagnostic.contains("status reports 3")));
    assert!(to_text(&plan.value).expect("render plan").contains("focused-object-corpus-bound"));
    fs::remove_dir_all(&workspace).expect("cleanup temp workspace");
}

#[test]
fn source_scope_classifies_inventory_path_as_actionable() {
    let inventory = source_inventory("src/main.rs");
    let finding = source_finding(FindingSpec {
        lint: MODULE_FILE_COUNT_LINT,
        location: "src/main.rs:1",
    });

    let classification = classify_source_scope_finding(&finding, &inventory);

    assert_eq!(classification.classification, CLASS_MOLTEN_OWNED_SOURCE);
    assert_eq!(classification.decision, DECISION_ACTIONABLE);
}

#[test]
fn source_scope_classifies_absent_workspace_source_as_external() {
    let inventory = source_inventory("src/main.rs");
    let finding = source_finding(FindingSpec {
        lint: UNDERSCORE_MODULE_LINT,
        location: "<WORKSPACE>/src/address_lookup.rs:1",
    });

    let classification = classify_source_scope_finding(&finding, &inventory);

    assert_eq!(classification.classification, CLASS_GENERATED_REMAP_SOURCE);
    assert_eq!(classification.decision, DECISION_IGNORE_EXTERNAL);
}

#[test]
fn source_scope_blocks_unknown_uninventoried_paths() {
    let inventory = source_inventory("src/main.rs");
    let finding = source_finding(FindingSpec {
        lint: MODULE_FILE_COUNT_LINT,
        location: "generated/address_lookup.rs:1",
    });

    let classification = classify_source_scope_finding(&finding, &inventory);

    assert_eq!(classification.classification, CLASS_UNKNOWN_SOURCE);
    assert_eq!(classification.decision, DECISION_BLOCKED);
}

#[test]
fn surface_directory_entries_cover_child_files_only() {
    assert!(surface_covers(SurfaceEntry("src/harness/schema.rs"), "src/harness/schema.rs"));
    assert!(surface_covers(SurfaceEntry("src/harness/schema/"), "src/harness/schema/trace/events.rs"));
    assert!(!surface_covers(SurfaceEntry("src/harness/schema/"), "src/harness/schemata.rs"));
    assert!(!surface_covers(SurfaceEntry("src/harness/schema.rs"), "src/harness/schema.rs.bak"));
    let harness = SURFACES.iter().find(|surface| surface.name == "harness-and-gates").expect("harness surface");
    assert!(
        harness
            .files
            .iter()
            .any(|entry| surface_covers(SurfaceEntry(entry), "src/harness/schema/model/intake.rs"))
    );
    assert!(harness.files.iter().any(|entry| surface_covers(SurfaceEntry(entry), "src/harness/schema.rs")));
}

fn temp_dir(name: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-octet-remediation-{name}-{}-{id}", std::process::id()));
    let remove_error = match fs::remove_dir_all(&path) {
        Ok(()) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => Some(error.to_string()),
    };
    assert!(remove_error.is_none(), "remove temp dir before test: {remove_error:?}");
    fs::create_dir_all(&path).expect("create temp dir");
    path
}

struct ArtifactFixture {
    status: String,
    summary: &'static str,
    object_corpus: &'static str,
}

struct FindingSpec<'a> {
    lint: &'a str,
    location: &'a str,
}

fn write_artifacts(dir: &Path, fixture: ArtifactFixture) -> Result<()> {
    fs::write(dir.join(STATUS_NAME), fixture.status)?;
    fs::write(dir.join(SUMMARY_NAME), fixture.summary)?;
    fs::write(dir.join(OBJECT_CORPUS_RECEIPT_NAME), fixture.object_corpus)?;
    Ok(())
}

fn status_json(total_findings: u64) -> String {
    format!(
        r#"{{"status":"warning-only","exit_code":0,"output_format":"human","metadata":{{"tool_name":"cargo-octet","tool_version":"0.1.0","rustc_version":"rustc test","toolchain":"nightly-test","profile_name":"workspace-metadata","profile_hash":"b3:profile","config_hash":"b3:config"}},"total_findings":{total_findings},"warning_findings":{total_findings},"error_findings":0,"autofixable_findings":0}}"#
    )
}

fn source_inventory(path: &str) -> std::collections::BTreeSet<String> {
    std::collections::BTreeSet::from([path.to_string()])
}

fn source_finding(spec: FindingSpec<'_>) -> FindingIndexEntry {
    FindingIndexEntry {
        lint: spec.lint.to_string(),
        crate_name: "molten".to_string(),
        location: spec.location.to_string(),
        file: location_file(spec.location),
        count: 1,
    }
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
