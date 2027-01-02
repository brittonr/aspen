use super::*;

pub(super) fn input(dir: &Path) -> LintCheckInput {
    LintCheckInput {
        artifacts_dir: dir.to_path_buf(),
        profile: STRICT_PROFILE.to_string(),
    }
}

pub(super) fn receipt_findings_ref(value: &IoValue) -> String {
    let fields = value.collect_simple_record("octet-gate-receipt-v1", Some(15)).expect("gate receipt");
    let findings_value = value_to_iovalue(&fields[6]);
    let findings = findings_value.collect_simple_record("findings", Some(1)).expect("findings");
    let some = findings[0].collect_simple_record("some", Some(1)).expect("some findings ref");
    some[0].as_string().expect("findings ref string").into_owned()
}

pub(super) fn baseline_input(dir: &Path, expires_at: &str) -> WarningBaselineInput {
    WarningBaselineInput {
        artifacts_dir: dir.to_path_buf(),
        created_at: "2026-05-31T00:00:00Z".to_string(),
        expires_at: expires_at.to_string(),
        target_next: None,
    }
}

pub(super) fn baseline_check_input(dir: &Path, baseline_value: &IoValue, as_of: &str) -> BaselineCheckInput {
    baseline_check_input_with_reviews(dir, baseline_value, as_of, Vec::new())
}

pub(super) fn baseline_check_input_with_reviews(
    dir: &Path,
    baseline_value: &IoValue,
    as_of: &str,
    review_values: Vec<IoValue>,
) -> BaselineCheckInput {
    BaselineCheckInput {
        artifacts_dir: dir.to_path_buf(),
        baseline_value: baseline_value.clone(),
        profile: QUARANTINE_PROFILE.to_string(),
        as_of: as_of.to_string(),
        review_values,
    }
}

pub(super) const COMMAND_TEXT: &str = "cargo octet check --artifact-dir target/octet";

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("octet-test-ref", vec![string(label)])).expect("test ref")
}

pub(super) fn test_b3_ref(label: &str) -> String {
    test_ref(label).replacen(BLAKE3_REF_PREFIX, B3_REF_PREFIX, 1)
}

pub(super) fn clean_gate_receipt_with_checks(checks: &[Check]) -> IoValue {
    let fingerprint_ref = test_ref("fingerprint");
    clean_gate_receipt_with_fingerprint_ref(&fingerprint_ref, checks)
}

pub(super) fn clean_gate_receipt_with_fingerprint_ref(fingerprint_ref: &str, checks: &[Check]) -> IoValue {
    let metadata = current_metadata();
    let policy = lint_policy_value(&LintCheckInput {
        artifacts_dir: PathBuf::from("target/octet"),
        profile: STRICT_PROFILE.to_string(),
    });
    let counts = FindingCounts::default();
    assert!(!fingerprint_ref.is_empty());
    assert!(!metadata.config_hash.is_empty());
    lint_attestation_value(LintAttestationInput {
        decision: "pass",
        policy_ref: &canonical_hash(&policy).expect("policy ref"),
        command_ref: Some(&test_ref("command")),
        status_ref: Some(&test_ref("status")),
        summary_ref: Some(&test_ref("summary")),
        structured_findings_ref: Some(&test_ref("findings")),
        object_corpus_ref: Some(&test_ref("object-corpus")),
        fingerprint_evidence_ref: Some(fingerprint_ref),
        config_hash: Some(&metadata.config_hash),
        profile_hash: Some(&metadata.profile_hash),
        toolchain: Some("nightly-test-toolchain"),
        counts: &counts,
        diagnostics: &[],
        checks,
    })
}

pub(super) fn write_artifacts(dir: &Path, status: impl AsRef<str>, summary: &str, object_corpus: impl AsRef<str>) {
    fs::create_dir_all(dir).expect("create temp dir");
    fs::write(dir.join(COMMAND_NAME), format!("{COMMAND_TEXT}\n")).expect("write command");
    fs::write(dir.join(STATUS_NAME), status.as_ref()).expect("write status");
    fs::write(dir.join(SUMMARY_NAME), summary).expect("write summary");
    fs::write(dir.join(OBJECT_CORPUS_RECEIPT_NAME), object_corpus.as_ref()).expect("write object corpus");
}

pub(super) fn warning_status_json() -> String {
    status_json(StatusJsonSpec {
        status: "warning-only",
        total_findings: 3,
        warning_findings: 3,
        error_findings: 0,
        autofixable_findings: 1,
        tool_version: SUPPORTED_OCTET_TOOL_VERSION,
        metadata: current_metadata(),
    })
}

pub(super) fn clean_status_json() -> String {
    status_json(StatusJsonSpec {
        status: "clean",
        total_findings: 0,
        warning_findings: 0,
        error_findings: 0,
        autofixable_findings: 0,
        tool_version: SUPPORTED_OCTET_TOOL_VERSION,
        metadata: current_metadata(),
    })
}

pub(super) fn noncritical_status_json(total: u64) -> String {
    status_json(StatusJsonSpec {
        status: "warning-only",
        total_findings: total,
        warning_findings: total,
        error_findings: 0,
        autofixable_findings: 0,
        tool_version: SUPPORTED_OCTET_TOOL_VERSION,
        metadata: current_metadata(),
    })
}

pub(super) fn critical_status_json() -> String {
    status_json(StatusJsonSpec {
        status: "warning-only",
        total_findings: 1,
        warning_findings: 1,
        error_findings: 0,
        autofixable_findings: 0,
        tool_version: SUPPORTED_OCTET_TOOL_VERSION,
        metadata: current_metadata(),
    })
}

pub(super) fn stale_status_json() -> String {
    status_json(StatusJsonSpec {
        status: "clean",
        total_findings: 0,
        warning_findings: 0,
        error_findings: 0,
        autofixable_findings: 0,
        tool_version: SUPPORTED_OCTET_TOOL_VERSION,
        metadata: ExpectedMetadata {
            config_hash: "b3:stale-config".to_string(),
            profile_hash: "b3:stale-profile".to_string(),
        },
    })
}

pub(super) fn unsupported_tool_version_status_json() -> String {
    status_json(StatusJsonSpec {
        status: "clean",
        total_findings: 0,
        warning_findings: 0,
        error_findings: 0,
        autofixable_findings: 0,
        tool_version: "9.9.9",
        metadata: current_metadata(),
    })
}

pub(super) fn current_metadata() -> ExpectedMetadata {
    expected_metadata_for_command(COMMAND_TEXT, &capture_workspace()).expect("compute current octet metadata")
}

pub(super) struct StatusJsonSpec<'a> {
    pub(super) status: &'a str,
    pub(super) total_findings: u64,
    pub(super) warning_findings: u64,
    pub(super) error_findings: u64,
    pub(super) autofixable_findings: u64,
    pub(super) tool_version: &'a str,
    pub(super) metadata: ExpectedMetadata,
}

pub(super) fn status_json(spec: StatusJsonSpec<'_>) -> String {
    format!(
        r#"{{
  "status": "{}",
  "exit_code": 0,
  "output_format": "human",
  "metadata": {{
"tool_name": "cargo-octet",
"tool_version": "{}",
"rustc_version": "rustc 1.96.0-nightly",
"toolchain": "nightly-2026-03-21-x86_64-unknown-linux-gnu",
"profile_hash": "{}",
"config_hash": "{}"
  }},
  "total_findings": {},
  "warning_findings": {},
  "error_findings": {},
  "autofixable_findings": {},
  "cargo_process_exit": {{"classification": "success", "code": 0}}
}}"#,
        spec.status,
        spec.tool_version,
        spec.metadata.profile_hash,
        spec.metadata.config_hash,
        spec.total_findings,
        spec.warning_findings,
        spec.error_findings,
        spec.autofixable_findings,
    )
}

pub(super) fn warning_summary() -> &'static str {
    "--- octet summary ---\nStatus: warning-only\nFindings: 3\nWarnings: 3\nErrors: 0\n\nBy lint:\n  no_unwrap 1\n  function_length 2\n\nIndex:\n"
}

pub(super) fn clean_summary() -> &'static str {
    "--- octet summary ---\nStatus: clean\nFindings: 0\nWarnings: 0\nErrors: 0\n\nBy lint:\n\nIndex:\n"
}

pub(super) fn noncritical_summary_one() -> &'static str {
    "--- octet summary ---\nStatus: warning-only\nFindings: 1\nWarnings: 1\nErrors: 0\n\nBy lint:\n  function_length 1\n\nIndex:\n  F1 function_length molten src/example.rs:10\n"
}

pub(super) fn noncritical_summary_two() -> &'static str {
    "--- octet summary ---\nStatus: warning-only\nFindings: 2\nWarnings: 2\nErrors: 0\n\nBy lint:\n  function_length 1\n  bool_naming 1\n\nIndex:\n  F1 function_length molten src/example.rs:10\n  F2 bool_naming molten src/example.rs:20\n"
}

pub(super) fn critical_summary() -> &'static str {
    "--- octet summary ---\nStatus: warning-only\nFindings: 1\nWarnings: 1\nErrors: 0\n\nBy lint:\n  no_unwrap 1\n\nIndex:\n  F1 no_unwrap molten src/example.rs:30\n"
}

pub(super) fn object_corpus_json() -> String {
    format!(
        r#"{{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":6,"source_paths":["crates/molten-octet/src/lib.rs","src/job/dag.rs","src/main.rs","src/node/daemon.rs","src/node/runtime.rs","src/upgrades/mod.rs"],"object_set_hash":"{}","pure_cache_blocked_count":6}}"#,
        test_b3_ref("object-set")
    )
}

pub(super) fn object_corpus_with_replay_inventory_json() -> String {
    format!(
        r#"{{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":1,"source_paths":["src/main.rs"],"object_set_hash":"{}","pure_cache_blocked_count":1,"replay":{{"command":"cargo octet object corpus receipt --output RECEIPT.json crates/molten-octet/src/lib.rs src/job/dag.rs src/main.rs src/node/daemon.rs src/node/runtime.rs src/upgrades/mod.rs"}}}}"#,
        test_b3_ref("object-set")
    )
}

pub(super) fn object_corpus_without_critical_inventory_json() -> String {
    format!(
        r#"{{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":1,"source_paths":["src/main.rs"],"object_set_hash":"{}","pure_cache_blocked_count":1,"replay":{{"command":"cargo octet object corpus receipt --output RECEIPT.json src/main.rs"}}}}"#,
        test_b3_ref("object-set")
    )
}

pub(super) fn object_corpus_with_malformed_object_set_hash_json() -> &'static str {
    r#"{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":6,"source_paths":["crates/molten-octet/src/lib.rs","src/job/dag.rs","src/main.rs","src/node/daemon.rs","src/node/runtime.rs","src/upgrades/mod.rs"],"object_set_hash":"b3:test-object-set","pure_cache_blocked_count":6}"#
}

pub(super) fn pin_built_workspace() -> manifest_override::PinGuard {
    manifest_override::pin(manifest_override::RootFiles {
        cargo: BUILT_CARGO_MANIFEST,
        dylint: BUILT_DYLINT_POLICY,
    })
}

pub(super) fn temp_dir(label: &str) -> PathBuf {
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-octet-gate-{label}-{}-{nanos}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    dir
}
