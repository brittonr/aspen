use super::super::*;

pub(in super::super) fn read_import_files(
    artifacts_dir: &Path,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> InputFiles {
    InputFiles {
        command: read_required_file(
            artifacts_dir,
            RequiredFileSpec {
                name: COMMAND_NAME,
                check_name: "ledger-command-artifact-present",
            },
            checks,
            diagnostics,
        ),
        status_file: read_required_file(
            artifacts_dir,
            RequiredFileSpec {
                name: STATUS_NAME,
                check_name: "ledger-status-artifact-present",
            },
            checks,
            diagnostics,
        ),
        summary: read_required_file(
            artifacts_dir,
            RequiredFileSpec {
                name: SUMMARY_NAME,
                check_name: "ledger-summary-artifact-present",
            },
            checks,
            diagnostics,
        ),
        object_corpus: read_required_file(
            artifacts_dir,
            RequiredFileSpec {
                name: OBJECT_CORPUS_RECEIPT_NAME,
                check_name: "ledger-object-corpus-artifact-present",
            },
            checks,
            diagnostics,
        ),
    }
}

pub(in super::super) fn raw_values(files: &InputFiles) -> Vec<IoValue> {
    let entries = [
        (
            files.command.as_ref(),
            "octet-command-artifact-v1",
            molten_preserves_shell::OCTET_COMMAND_ARTIFACT_SCHEMA,
            COMMAND_NAME,
        ),
        (
            files.status_file.as_ref(),
            "octet-status-artifact-v1",
            molten_preserves_shell::OCTET_STATUS_ARTIFACT_SCHEMA,
            STATUS_NAME,
        ),
        (
            files.summary.as_ref(),
            "octet-summary-artifact-v1",
            molten_preserves_shell::OCTET_SUMMARY_ARTIFACT_SCHEMA,
            SUMMARY_NAME,
        ),
        (
            files.object_corpus.as_ref(),
            "octet-object-corpus-artifact-v1",
            molten_preserves_shell::OCTET_OBJECT_CORPUS_ARTIFACT_SCHEMA,
            OBJECT_CORPUS_RECEIPT_NAME,
        ),
    ];
    let mut values = Vec::with_capacity(MAX_OCTET_ARTIFACT_VALUES);
    for (file, label, schema, name) in entries {
        if let Some(file) = file {
            values.push(raw_lint_artifact_value(RawArtifactMeta { label, schema, name }, file));
        }
    }
    debug_assert!(values.len() <= entries.len());
    debug_assert!(values.len() <= MAX_OCTET_ARTIFACT_VALUES);
    values
}

pub(in super::super) fn add_structured_value(
    values: &mut impl molten_preserves_core::bounded::VecSink<IoValue>,
    files: &InputFiles,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    let status = parse_status(files.status_file.as_ref(), checks, diagnostics);
    if let Some((status, status_file, summary)) = status
        .as_ref()
        .zip(files.status_file.as_ref())
        .zip(files.summary.as_ref())
        .map(|((status, status_file), summary)| (status, status_file, summary))
    {
        let (structured, unkeyed) = structured_diagnostics_value(status_file, summary, status);
        if unkeyed == 0 {
            values.push_item(structured);
        } else {
            push_diagnostic(diagnostics, format!("structured findings omitted stable keys for {unkeyed} findings"));
        }
    }
}

pub(in super::super) fn add_fingerprint_value(
    values: &mut impl molten_preserves_core::bounded::VecSink<IoValue>,
    files: &InputFiles,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Result<()> {
    let object_corpus_receipt = validate_object_corpus(files.object_corpus.as_ref(), checks, diagnostics);
    if let Some((object_corpus_receipt, object_corpus)) =
        object_corpus_receipt.as_ref().zip(files.object_corpus.as_ref())
        && let Some(source_closure_ref) = ambient_source_closure_ref(object_corpus_receipt)?
    {
        values.push_item(lint_fingerprint_evidence_value(object_corpus, object_corpus_receipt, &source_closure_ref)?);
    }
    Ok(())
}

pub fn build_review_manifest(input: &ReviewManifestInput) -> Result<ReviewManifestArtifact> {
    if input.finding_keys.is_empty() {
        return Err(Failure::invalid_harness("octet review manifest requires at least one finding key"));
    }
    let review_value = record("octet-review-manifest-v1", vec![
        string(OCTET_REVIEW_MANIFEST_SCHEMA),
        record("profile", vec![string(&input.profile)]),
        record("expires-at", vec![string(&input.expires_at)]),
        record("finding-keys", vec![sequence(input.finding_keys.iter().map(string).collect())]),
        record("rationale", vec![string(&input.rationale)]),
        checks_value(&[
            Check {
                name: "exact-finding-keys",
                status: "pass",
            },
            Check {
                name: "temporary-review",
                status: "pass",
            },
        ]),
    ]);
    let review_ref = canonical_hash(&review_value)?;
    debug_assert!(!input.finding_keys.is_empty());
    debug_assert!(!review_ref.is_empty());
    Ok(ReviewManifestArtifact {
        review_ref,
        review_value,
    })
}

pub fn check_warning_snapshot(input: &BaselineCheckInput) -> Result<BaselineEvaluation> {
    let baseline = parse_warning_baseline(&input.baseline_value)?;
    let mut checks = Vec::new();
    let mut diagnostics = Vec::new();
    let run = read_current_lint_run(&input.artifacts_dir, &capture_workspace(), &mut checks, &mut diagnostics)?;
    let reviews = parse_review_manifests(&input.review_values)?;
    let review_refs = reviews.iter().map(|review| review.review_ref.clone()).collect::<Vec<_>>();
    let facts = BaselineFacts {
        has_bound_review_refs: baseline.review_refs.is_empty()
            || baseline
                .review_refs
                .iter()
                .all(|baseline_ref| review_refs.iter().any(|review_ref| review_ref == baseline_ref)),
        is_profile_allowed: baseline.allowed_profiles.iter().any(|profile| profile == &input.profile),
        is_baseline_current: baseline.expires_at.as_str() >= input.as_of.as_str(),
        is_config_current: run.status.metadata.config_hash == baseline.config_hash,
        is_profile_hash_current: run.status.metadata.profile_hash == baseline.profile_hash,
        is_within_shrink_target: run.status.total_findings <= baseline.target_next,
        has_zero_unkeyed_findings: run.unkeyed_findings == 0,
    };
    let new_findings = finding_count_delta(&run.findings, &baseline.findings, DeltaKind::NewOrIncreased);
    let removed_findings = finding_count_delta(&run.findings, &baseline.findings, DeltaKind::Removed);
    let unchanged_findings = finding_intersection(&run.findings, &baseline.findings);
    let review_window = ReviewWindow {
        profile: &input.profile,
        as_of: &input.as_of,
    };
    let critical_unreviewed = run
        .findings
        .values()
        .filter(|finding| is_critical_lint(&finding.lint))
        .filter(|finding| !finding_is_reviewed(finding, &reviews, review_window))
        .cloned()
        .collect::<Vec<_>>();

    push_baseline_checks(&mut checks, &facts, &new_findings, &critical_unreviewed);
    push_baseline_diagnostics(&mut diagnostics, DiagnosticInput {
        input,
        baseline: &baseline,
        run: &run,
        facts: &facts,
        new_findings: &new_findings,
        critical_unreviewed: &critical_unreviewed,
    });

    let decision = if checks.iter().all(|check| check.status == "pass") {
        "pass"
    } else {
        "deny"
    }
    .to_string();
    let receipt_value = baseline_receipt_value(BaselineReceiptInput {
        decision: &decision,
        baseline_ref: &baseline.baseline_ref,
        status_ref: &run.status_ref,
        new_findings: &new_findings,
        removed_findings: &removed_findings,
        unchanged_findings: &unchanged_findings,
        critical_unreviewed: &critical_unreviewed,
        review_refs: &review_refs,
        expired: !facts.is_baseline_current,
        diagnostics: &diagnostics,
        checks: &checks,
    });
    let receipt_ref = canonical_hash(&receipt_value)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(BaselineEvaluation {
        decision,
        receipt_ref,
        receipt_value,
        diagnostics,
    })
}

pub(in super::super) fn push_baseline_checks(
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    facts: &BaselineFacts,
    new_findings: &[FindingEntry],
    critical_unreviewed: &[FindingEntry],
) {
    push_check(checks, "baseline-profile-allowed", facts.is_profile_allowed);
    push_check(checks, "baseline-not-expired", facts.is_baseline_current);
    push_check(checks, "baseline-config-current", facts.is_config_current);
    push_check(checks, "baseline-profile-current", facts.is_profile_hash_current);
    push_check(checks, "baseline-no-new-findings", new_findings.is_empty());
    push_check(checks, "baseline-no-unkeyed-findings", facts.has_zero_unkeyed_findings);
    push_check(checks, "baseline-critical-reviewed", critical_unreviewed.is_empty());
    push_check(checks, "baseline-review-refs-bound", facts.has_bound_review_refs);
    push_check(checks, "baseline-shrink-target", facts.is_within_shrink_target);
}

pub(in super::super) fn push_baseline_diagnostics(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    context: DiagnosticInput<'_>,
) {
    let (f, b, r) = (&context.facts, context.baseline, context.run);
    if !f.is_profile_allowed {
        push_diagnostic(diagnostics, format!("baseline does not allow profile `{}`", context.input.profile));
    }
    if !f.is_baseline_current {
        let msg = format!("octet warning baseline expired at {} as_of {}", b.expires_at, context.input.as_of);
        push_diagnostic(diagnostics, msg);
    }
    if !f.is_config_current {
        let msg = format!(
            "baseline config hash mismatch: baseline={} current={}",
            b.config_hash, r.status.metadata.config_hash
        );
        push_diagnostic(diagnostics, msg);
    }
    if !f.is_profile_hash_current {
        let msg = format!(
            "baseline profile hash mismatch: baseline={} current={}",
            b.profile_hash, r.status.metadata.profile_hash
        );
        push_diagnostic(diagnostics, msg);
    }
    if !context.new_findings.is_empty() {
        push_diagnostic(diagnostics, format!("new or increased octet findings: {}", context.new_findings.len()));
    }
    if !f.has_zero_unkeyed_findings {
        push_diagnostic(diagnostics, format!("unkeyed octet findings: {}", r.unkeyed_findings));
    }
    if !context.critical_unreviewed.is_empty() {
        push_diagnostic(
            diagnostics,
            format!("unreviewed critical baseline findings: {}", context.critical_unreviewed.len()),
        );
    }
    if !f.has_bound_review_refs {
        push_diagnostic(diagnostics, "baseline references review manifests not supplied to check".to_string());
    }
    if !f.is_within_shrink_target {
        let msg =
            format!("baseline burn-down target exceeded: current={} target={}", r.status.total_findings, b.target_next);
        push_diagnostic(diagnostics, msg);
    }
    debug_assert!(!context.input.profile.is_empty());
    debug_assert!(!b.expires_at.is_empty());
}
