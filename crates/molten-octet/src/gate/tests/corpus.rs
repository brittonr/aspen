use super::*;

#[derive(Default)]
struct InMemoryArtifactLedger {
    records: std::cell::RefCell<Vec<(PathBuf, String, IoValue)>>,
}

impl OctetArtifactLedger for InMemoryArtifactLedger {
    fn import_artifact(&self, ledger_root: &Path, value: &IoValue) -> Result<String> {
        let artifact_ref = canonical_hash(value)?;
        self.records.borrow_mut().push((ledger_root.to_path_buf(), artifact_ref.clone(), value.clone()));
        Ok(artifact_ref)
    }
}

#[test]
pub(super) fn object_corpus_with_malformed_object_set_hash_denies() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("malformed-object-set-hash");
    write_artifacts(&dir, clean_status_json(), clean_summary(), object_corpus_with_malformed_object_set_hash_json());
    let evaluation = evaluate_octet_gate(&input(&dir)).expect("evaluate octet gate");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("object_set_hash fingerprint")));
}

#[test]
pub(super) fn object_corpus_without_fingerprint_or_critical_paths_denies() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("incomplete-object-corpus");
    write_artifacts(
        &dir,
        clean_status_json(),
        clean_summary(),
        r#"{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":1}"#,
    );
    let evaluation = evaluate_octet_gate(&input(&dir)).expect("evaluate octet gate");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("object_set_hash fingerprint")));
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("required critical paths")));
}

#[test]
pub(super) fn noncanonical_command_denies() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("bad-command");
    write_artifacts(&dir, clean_status_json(), clean_summary(), object_corpus_json());
    fs::write(dir.join(COMMAND_NAME), "cargo check\n").expect("write bad command");
    let evaluation = evaluate_octet_gate(&input(&dir)).expect("evaluate octet gate");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("noncanonical")));
}

#[test]
pub(super) fn imports_raw_octet_artifacts_and_derived_evidence_to_ledger() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("artifact-ledger-import");
    let ledger_root = dir.join("ledger");
    write_artifacts(&dir, noncritical_status_json(1), noncritical_summary_one(), object_corpus_json());
    let ledger = InMemoryArtifactLedger::default();
    let imported = import_octet_artifacts_to_ledger_with(
        &OctetArtifactLedgerInput {
            artifacts_dir: dir.clone(),
            ledger_root: ledger_root.clone(),
        },
        &ledger,
    )
    .expect("import octet artifacts");

    assert_eq!(imported.decision, "pass");
    let records = ledger.records.borrow();
    assert_eq!(records.len(), imported.imported_refs.len());
    assert!(records.iter().all(|(root, _, _)| root == &ledger_root));
    for label in [
        "octet-command-artifact-v1",
        "octet-status-artifact-v1",
        "octet-summary-artifact-v1",
        "octet-object-corpus-artifact-v1",
        "octet-structured-findings-v1",
        "octet-fingerprint-evidence-v1",
    ] {
        assert!(
            records.iter().any(|(_, _, value)| value.collect_simple_record(label, None).is_some()),
            "missing imported artifact {label}"
        );
    }
}

#[test]
pub(super) fn gate_receipt_binds_structured_findings_ref_to_summary_index() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("structured-findings-ref");
    write_artifacts(&dir, noncritical_status_json(1), noncritical_summary_one(), object_corpus_json());
    let first = evaluate_octet_gate(&input(&dir)).expect("first gate");
    let changed_summary = "--- octet summary ---\nStatus: warning-only\nFindings: 1\nWarnings: 1\nErrors: 0\n\nBy lint:\n  function_length 1\n\nIndex:\n  F1 function_length molten src/changed.rs:99\n";
    write_artifacts(&dir, noncritical_status_json(1), changed_summary, object_corpus_json());
    let second = evaluate_octet_gate(&input(&dir)).expect("second gate");

    assert_ne!(receipt_findings_ref(&first.receipt_value), receipt_findings_ref(&second.receipt_value));
}

#[test]
pub(super) fn baseline_check_passes_identical_noncritical_warning() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("baseline-pass");
    write_artifacts(&dir, noncritical_status_json(1), noncritical_summary_one(), object_corpus_json());
    let baseline = build_octet_warning_baseline(&baseline_input(&dir, "9999-01-01T00:00:00Z")).expect("write baseline");
    let evaluation =
        check_octet_warning_baseline(&baseline_check_input(&dir, &baseline.baseline_value, "2026-05-31T00:00:00Z"))
            .expect("check baseline");

    assert_eq!(evaluation.decision, "pass");
}

#[test]
pub(super) fn missing_status_denies_with_receipt() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("missing-status");
    fs::create_dir_all(&dir).expect("create temp dir");
    fs::write(dir.join(COMMAND_NAME), "cargo octet check --artifact-dir target/octet\n").expect("write command");
    fs::write(dir.join(SUMMARY_NAME), clean_summary()).expect("write summary");
    fs::write(dir.join(OBJECT_CORPUS_RECEIPT_NAME), object_corpus_json()).expect("write object corpus");

    let evaluation = evaluate_octet_gate(&input(&dir)).expect("evaluate octet gate");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains(STATUS_NAME)));
}

#[test]
pub(super) fn malformed_status_denies_with_receipt() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("malformed-status");
    write_artifacts(&dir, "{", clean_summary(), object_corpus_json());
    let evaluation = evaluate_octet_gate(&input(&dir)).expect("evaluate octet gate");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("malformed status.json")));
}
