use super::super::super::*;

// Workspace-evaluation adapters (gate, baseline and remediation over a local Octet run) capture one
// capability-scoped observation of the working directory; metadata validation consumes these bytes
// and never consults process environment or the filesystem. In-node source-gate consumers use
// `built_workspace`; release promotion observes the candidate root it names with
// `capture_workspace_in`.
pub(in crate::verdict) fn capture_workspace() -> std::result::Result<WorkspaceSnapshot, String> {
    if let Some(snapshot) = pinned_workspace_snapshot() {
        return Ok(snapshot);
    }
    let root = cap_std::fs::Dir::open_ambient_dir(".", cap_std::ambient_authority())
        .map_err(|error| format!("current_dir: {error}"))?;
    capture_workspace_in(&root)
}

/// One observation of the root `Cargo.toml` and `dylint.toml` under `root`.
pub(in crate::verdict) fn capture_workspace_in(
    root: &cap_std::fs::Dir,
) -> std::result::Result<WorkspaceSnapshot, String> {
    let manifest_path = PathBuf::from("Cargo.toml");
    let manifest = root
        .read_to_string(&manifest_path)
        .map_err(|error| format!("read {}: {error}", manifest_path.display()))?;
    let files = ["Cargo.toml", "dylint.toml"]
        .into_iter()
        .map(|path| LintFileHashEntry {
            hash: root.read(path).ok().and_then(|bytes| b3_ref_from_bytes(&bytes).ok()),
            path: path.to_string(),
        })
        .collect();
    Ok(WorkspaceSnapshot {
        manifest_path,
        manifest,
        files,
    })
}

pub(in crate::verdict) fn b3_full_hash(input: &str) -> String {
    format!("b3:{}", blake3::hash(input.as_bytes()).to_hex())
}

#[octet::sealed_enum]
pub(in crate::verdict) enum DeltaKind {
    NewOrIncreased,
    Removed,
}

pub(in crate::verdict) struct BaselineReceiptInput<'a> {
    pub(in crate::verdict) decision: &'a str,
    pub(in crate::verdict) baseline_ref: &'a str,
    pub(in crate::verdict) status_ref: &'a str,
    pub(in crate::verdict) new_findings: &'a [FindingEntry],
    pub(in crate::verdict) removed_findings: &'a [FindingEntry],
    pub(in crate::verdict) unchanged_findings: &'a [FindingEntry],
    pub(in crate::verdict) critical_unreviewed: &'a [FindingEntry],
    pub(in crate::verdict) review_refs: &'a [String],
    pub(in crate::verdict) expired: bool,
    pub(in crate::verdict) diagnostics: &'a [String],
    pub(in crate::verdict) checks: &'a [Check],
}

pub(in crate::verdict) struct WarningBaselineValueInput<'a> {
    pub(in crate::verdict) run: &'a CurrentLintRun,
    pub(in crate::verdict) created_at: &'a str,
    pub(in crate::verdict) expires_at: &'a str,
    pub(in crate::verdict) target_next: u64,
    pub(in crate::verdict) source_snapshot_ref: &'a str,
    pub(in crate::verdict) checks: &'a [Check],
}

pub(in crate::verdict) fn read_current_lint_run(
    artifacts_dir: &Path,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Result<CurrentLintRun> {
    let command = read_required_file(
        artifacts_dir,
        RequiredFileSpec {
            name: COMMAND_NAME,
            check_name: "baseline-command-artifact-present",
        },
        checks,
        diagnostics,
    );
    let status_file = read_required_file(
        artifacts_dir,
        RequiredFileSpec {
            name: STATUS_NAME,
            check_name: "baseline-status-artifact-present",
        },
        checks,
        diagnostics,
    );
    let summary = read_required_file(
        artifacts_dir,
        RequiredFileSpec {
            name: SUMMARY_NAME,
            check_name: "baseline-summary-artifact-present",
        },
        checks,
        diagnostics,
    );
    let object_corpus = read_required_file(
        artifacts_dir,
        RequiredFileSpec {
            name: OBJECT_CORPUS_RECEIPT_NAME,
            check_name: "baseline-object-corpus-artifact-present",
        },
        checks,
        diagnostics,
    );
    let Some(status_file) = status_file else {
        return Err(Failure::invalid_harness("octet baseline requires status.json"));
    };
    let Some(summary) = summary else {
        return Err(Failure::invalid_harness("octet baseline requires summary.txt"));
    };
    let Some(object_corpus) = object_corpus else {
        return Err(Failure::invalid_harness("octet baseline requires object-corpus-receipt.json"));
    };
    let Some(status) = parse_status(Some(&status_file), checks, diagnostics) else {
        return Err(Failure::invalid_harness("octet baseline requires parseable status.json"));
    };
    validate_command(command.as_ref(), checks, diagnostics);
    validate_metadata_binding(command.as_ref(), Some(&status), workspace, checks, diagnostics);
    let has_valid_object_corpus = validate_object_corpus(Some(&object_corpus), checks, diagnostics).is_some();
    if !has_valid_object_corpus {
        return Err(Failure::invalid_harness("octet baseline requires valid object corpus receipt"));
    }
    let (findings, parsed_count) = parse_summary_findings(&summary, &status);
    let unkeyed_findings = status.total_findings.saturating_sub(parsed_count);
    push_check(checks, "baseline-findings-keyed", unkeyed_findings == 0);
    if unkeyed_findings > 0 {
        push_diagnostic(diagnostics, format!("summary omitted stable keys for {unkeyed_findings} findings"));
    }
    Ok(CurrentLintRun {
        status_ref: status_file.artifact_ref,
        summary_ref: summary.artifact_ref,
        object_corpus_ref: object_corpus.artifact_ref,
        status,
        findings,
        unkeyed_findings,
    })
}
