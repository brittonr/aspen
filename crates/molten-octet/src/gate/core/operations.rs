use super::super::*;

pub fn build_warning_baseline(input: &WarningBaselineInput) -> Result<WarningBaselineArtifact> {
    let mut checks = Vec::new();
    let mut diagnostics = Vec::new();
    let run = read_current_lint_run(&input.artifacts_dir, &capture_workspace(), &mut checks, &mut diagnostics)?;
    if checks.iter().any(|check| check.status != "pass") {
        return Err(Failure::invalid_harness(format!(
            "cannot create octet warning baseline from invalid artifacts: {}",
            diagnostics.join("; ")
        )));
    }
    let target_next = input.target_next.unwrap_or(run.status.total_findings);
    let critical_keys = critical_keys(&run.findings);
    let source_snapshot_ref = source_snapshot_ref(&run)?;
    let baseline_value = warning_baseline_value(&WarningBaselineValueInput {
        run: &run,
        created_at: &input.created_at,
        expires_at: &input.expires_at,
        target_next,
        source_snapshot_ref: &source_snapshot_ref,
        checks: &checks,
    });
    let baseline_ref = canonical_hash(&baseline_value)?;
    debug_assert!(checks.iter().all(|check| check.status == "pass"));
    debug_assert!(!baseline_ref.is_empty());
    Ok(WarningBaselineArtifact {
        baseline_ref,
        baseline_value,
        finding_count: run.status.total_findings,
        critical_count: critical_keys.len() as u64,
    })
}

/// Narrow persistence port for importing canonical Octet evidence artifacts into a ledger.
pub trait OctetArtifactLedger {
    fn import_artifact(&self, ledger_root: &Path, value: &IoValue) -> Result<String>;
}

pub fn import_lint_artifacts_to_ledger_with(
    input: &ArtifactLedgerInput,
    ledger: &impl OctetArtifactLedger,
) -> Result<ArtifactLedgerImport> {
    let mut checks = Vec::new();
    let mut diagnostics = Vec::new();
    let files = read_import_files(&input.artifacts_dir, &mut checks, &mut diagnostics);
    let mut values = raw_values(&files);
    add_structured_value(&mut values, &files, &mut checks, &mut diagnostics);
    add_fingerprint_value(&mut values, &files, &mut checks, &mut diagnostics)?;
    ensure_count_at_most(
        CountBound {
            actual: values.len(),
            maximum: MAX_OCTET_IMPORTED_REFS,
        },
        "octet imported artifacts",
    )?;
    let mut imported_refs = Vec::with_capacity(values.len());
    for value in &values {
        imported_refs.push(ledger.import_artifact(&input.ledger_root, value)?);
    }
    push_check(&mut checks, "octet-ledger-imports", !imported_refs.is_empty());
    let decision = if checks.iter().all(|check| check.status == "pass") {
        "pass"
    } else {
        "deny"
    };
    let artifacts_dir_str = input.artifacts_dir.to_string_lossy();
    let receipt_value = artifact_ledger_entry_value(
        LedgerEntrySummary {
            decision,
            artifacts_dir: &artifacts_dir_str,
        },
        &imported_refs,
        &diagnostics,
        &checks,
    );
    let receipt_ref = canonical_hash(&receipt_value)?;
    debug_assert_eq!(imported_refs.len(), values.len());
    debug_assert!(!receipt_ref.is_empty());
    Ok(ArtifactLedgerImport {
        decision: decision.to_string(),
        imported_refs,
        receipt_ref,
        receipt_value,
        diagnostics,
    })
}
