use super::*;

pub fn run_lint_check(input: &LintCheckInput) -> Result<LintCheckEvaluation> {
    let workspace = capture_workspace();
    let mut checks = Vec::new();
    let mut diagnostics = Vec::new();

    push_initial_checks(input, &mut checks, &mut diagnostics);
    let files = read_required_inputs(&input.artifacts_dir, &mut checks, &mut diagnostics);
    let status = parse_status(files.status_file.as_ref(), &mut checks, &mut diagnostics);
    let lint_counts = parse_summary_lints(files.summary.as_ref(), &mut checks, &mut diagnostics);
    let object_corpus_receipt = validate_object_corpus(files.object_corpus.as_ref(), &mut checks, &mut diagnostics);
    let has_valid_object_corpus = object_corpus_receipt.is_some();
    let has_valid_command_shape = validate_command(files.command.as_ref(), &mut checks, &mut diagnostics);
    let has_current_metadata_binding =
        validate_metadata_binding(files.command.as_ref(), status.as_ref(), &workspace, &mut checks, &mut diagnostics);
    let counts = finding_counts(status.as_ref(), &lint_counts);
    let source_closure_ref = object_corpus_receipt.as_ref().map(ambient_source_closure_ref).transpose()?.flatten();
    let evidence = derive_evidence(EvidenceInput {
        status: status.as_ref(),
        status_file: files.status_file.as_ref(),
        summary: files.summary.as_ref(),
        object_corpus_receipt: object_corpus_receipt.as_ref(),
        object_corpus: files.object_corpus.as_ref(),
        source_closure_ref: source_closure_ref.as_deref(),
    })?;
    let has_artifact_bindings = files.command.is_some()
        && files.status_file.is_some()
        && files.summary.is_some()
        && files.object_corpus.is_some();

    push_outcome_checks(
        OutcomeFacts {
            status: status.as_ref(),
            counts: &counts,
            has_artifact_bindings,
            has_structured_findings_ref: evidence.structured_findings_ref.is_some(),
            structured_unkeyed: evidence.structured_unkeyed,
            has_fingerprint_evidence_ref: evidence.fingerprint_evidence_ref.is_some(),
        },
        &mut checks,
        &mut diagnostics,
    );

    let has_passing_gate_checks = checks.iter().all(|check| check.status == "pass")
        && has_valid_object_corpus
        && has_valid_command_shape
        && has_current_metadata_binding;
    let decision = if has_passing_gate_checks { "pass" } else { "deny" }.to_string();
    let policy_value = lint_policy_value(input);
    let policy_ref = canonical_hash(&policy_value)?;
    let receipt_value = lint_attestation_value(LintAttestationInput {
        decision: &decision,
        policy_ref: &policy_ref,
        command_ref: files.command.as_ref().map(|file| file.artifact_ref.as_str()),
        status_ref: files.status_file.as_ref().map(|file| file.artifact_ref.as_str()),
        summary_ref: files.summary.as_ref().map(|file| file.artifact_ref.as_str()),
        structured_findings_ref: evidence.structured_findings_ref.as_deref(),
        object_corpus_ref: files.object_corpus.as_ref().map(|file| file.artifact_ref.as_str()),
        fingerprint_evidence_ref: evidence.fingerprint_evidence_ref.as_deref(),
        config_hash: status.as_ref().map(|status| status.metadata.config_hash.as_str()),
        profile_hash: status.as_ref().map(|status| status.metadata.profile_hash.as_str()),
        toolchain: status.as_ref().map(|status| status.metadata.toolchain.as_str()),
        counts: &counts,
        diagnostics: &diagnostics,
        checks: &checks,
    });
    let receipt_ref = canonical_hash(&receipt_value)?;
    debug_assert!(!policy_ref.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(LintCheckEvaluation {
        decision,
        receipt_ref,
        receipt_value,
        diagnostics,
    })
}

pub(super) fn push_initial_checks(
    input: &LintCheckInput,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    let has_artifacts_dir = input.artifacts_dir.is_dir();
    push_check(checks, "artifacts-dir-present", has_artifacts_dir);
    if !has_artifacts_dir {
        push_diagnostic(diagnostics, format!("artifacts directory missing: {}", input.artifacts_dir.display()));
    }

    let is_profile_supported = input.profile == STRICT_PROFILE;
    push_check(checks, "profile-supported", is_profile_supported);
    if !is_profile_supported {
        push_diagnostic(diagnostics, format!("unsupported octet gate profile: {}", input.profile));
    }
}

pub(super) fn read_required_inputs(
    artifacts_dir: &Path,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> InputFiles {
    let mut read = |name, check_name| {
        read_required_file(artifacts_dir, RequiredFileSpec { name, check_name }, checks, diagnostics)
    };
    InputFiles {
        command: read(COMMAND_NAME, "command-artifact-present"),
        status_file: read(STATUS_NAME, "status-artifact-present"),
        summary: read(SUMMARY_NAME, "summary-artifact-present"),
        object_corpus: read(OBJECT_CORPUS_RECEIPT_NAME, "object-corpus-artifact-present"),
    }
}

pub(super) fn derive_evidence(input: EvidenceInput<'_>) -> Result<DerivedEvidence> {
    let structured_findings = input
        .status
        .zip(input.status_file)
        .zip(input.summary)
        .map(|((status, status_file), summary)| structured_diagnostics_value(status_file, summary, status));
    let structured_findings_ref =
        structured_findings.as_ref().map(|(value, _unkeyed)| canonical_hash(value)).transpose()?;
    let structured_unkeyed = structured_findings
        .as_ref()
        .map(|(_value, unkeyed)| *unkeyed)
        .unwrap_or_else(|| input.status.map_or(0, |status| status.total_findings));
    let fingerprint_evidence = input
        .object_corpus_receipt
        .zip(input.object_corpus)
        .zip(input.source_closure_ref)
        .map(|((receipt, file), closure_ref)| lint_fingerprint_evidence_value(file, receipt, closure_ref))
        .transpose()?;
    let fingerprint_evidence_ref = fingerprint_evidence.as_ref().map(canonical_hash).transpose()?;
    debug_assert_eq!(structured_findings.is_some(), structured_findings_ref.is_some());
    debug_assert_eq!(fingerprint_evidence.is_some(), fingerprint_evidence_ref.is_some());
    Ok(DerivedEvidence {
        structured_findings_ref,
        structured_unkeyed,
        fingerprint_evidence_ref,
    })
}

pub(super) fn push_outcome_checks(
    facts: OutcomeFacts<'_>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    let is_strict_status_clean = facts.status.is_some_and(|status| status.status == "clean");
    push_check(checks, "strict-status-clean", is_strict_status_clean);
    let denied_status = match facts.status {
        Some(status) if status.status == "clean" => None,
        Some(status) => Some(status),
        None => None,
    };
    if let Some(status) = denied_status {
        push_diagnostic(
            diagnostics,
            format!("strict profile denies octet status `{}` with {} findings", status.status, status.total_findings),
        );
    }

    let has_zero_critical_findings = facts.counts.critical == 0;
    push_check(checks, "no-critical-findings", has_zero_critical_findings);
    if facts.counts.critical > 0 {
        push_diagnostic(diagnostics, format!("unreviewed critical octet findings: {}", facts.counts.critical));
    }
    push_check(checks, "artifact-ref-binding", facts.has_artifact_bindings);
    push_check(checks, "structured-findings-bound", facts.has_structured_findings_ref);
    push_check(
        checks,
        "structured-findings-keyed",
        facts.has_structured_findings_ref && facts.structured_unkeyed == 0,
    );
    push_check(checks, "fingerprint-evidence-bound", facts.has_fingerprint_evidence_ref);

    if !facts.has_structured_findings_ref {
        push_diagnostic(diagnostics, "missing structured octet findings artifact".to_string());
    }
    if facts.has_structured_findings_ref && facts.structured_unkeyed > 0 {
        push_diagnostic(
            diagnostics,
            format!("structured octet findings omitted stable keys for {} findings", facts.structured_unkeyed),
        );
    }
    if !facts.has_fingerprint_evidence_ref {
        push_diagnostic(diagnostics, "missing octet fingerprint evidence artifact".to_string());
    }
    debug_assert_eq!(has_zero_critical_findings, facts.counts.critical == 0);
    debug_assert_eq!(is_strict_status_clean, facts.status.is_some_and(|status| status.status == "clean"));
}

/// Fabricated passing receipt for tests only. It is not Octet output and no production path may
/// reach it: the `test-fixtures` feature is enabled only by the crate's self dev-dependency.
// r[impl molten.octet_source_gate_receipt_validation.spec.test_fixture_isolation]
#[cfg(any(test, feature = "test-fixtures"))]
#[doc(hidden)]
pub fn synthetic_clean_lint_receipt_for_tests() -> Result<IoValue> {
    let object_corpus_ref = canonical_hash(&record("octet-test-ref", vec![string("object-corpus")]))?;
    let fingerprint_ref = canonical_hash(&record("octet-test-ref", vec![string("fingerprint")]))?;
    let refs = SyntheticEvidenceRefs {
        object_corpus_ref: &object_corpus_ref,
        fingerprint_ref: &fingerprint_ref,
    };
    synthetic_clean_lint_receipt_with_refs(refs, &Ok(built_workspace()))
}

#[cfg(any(test, feature = "test-fixtures"))]
pub(super) fn synthetic_clean_lint_receipt_with_refs(
    refs: SyntheticEvidenceRefs<'_>,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
) -> Result<IoValue> {
    let metadata = expected_metadata_for_command(DEFAULT_GATE_COMMAND, workspace)
        .map_err(|message| Failure::invalid_harness(format!("current octet metadata fixture: {message}")))?;
    let policy = lint_policy_value(&LintCheckInput {
        artifacts_dir: PathBuf::from("target/octet"),
        profile: STRICT_PROFILE.to_string(),
    });
    let counts = FindingCounts::default();
    let command_ref = canonical_hash(&record("octet-test-ref", vec![string("command")]))?;
    let status_ref = canonical_hash(&record("octet-test-ref", vec![string("status")]))?;
    let summary_ref = canonical_hash(&record("octet-test-ref", vec![string("summary")]))?;
    let findings_ref = canonical_hash(&record("octet-test-ref", vec![string("findings")]))?;
    debug_assert!(!command_ref.is_empty());
    debug_assert!(!status_ref.is_empty());
    Ok(lint_attestation_value(LintAttestationInput {
        decision: "pass",
        policy_ref: &canonical_hash(&policy)?,
        command_ref: Some(&command_ref),
        status_ref: Some(&status_ref),
        summary_ref: Some(&summary_ref),
        structured_findings_ref: Some(&findings_ref),
        object_corpus_ref: Some(refs.object_corpus_ref),
        fingerprint_evidence_ref: Some(refs.fingerprint_ref),
        config_hash: Some(&metadata.config_hash),
        profile_hash: Some(&metadata.profile_hash),
        toolchain: Some("nightly-test-toolchain"),
        counts: &counts,
        diagnostics: &[],
        checks: PASS_CHECKS,
    }))
}

pub(super) const UNQUALIFIED_FIXTURE_GATE_LABEL: &str = "octet-gate-fixture-v1";
pub(super) const UNQUALIFIED_FIXTURE_GATE_SCHEMA: &str = "molten.octet.gate-fixture.v1";

/// Stand-in for a source gate where no authenticated Octet output exists (local dogfood).
///
/// It is deliberately not an `octet-gate-receipt-v1`: every Octet validator and source-gate
/// consumer rejects it. Only explicit crate-internal fixture compositions bind it, and their
/// receipts record the strict Octet source-gate check as failed.
// r[impl molten.octet_source_gate_receipt_validation.spec.unqualified_fixture_denied]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnqualifiedFixtureGate {
    value: IoValue,
    gate_ref: String,
    validation_ref: String,
}

impl UnqualifiedFixtureGate {
    /// Constructs an unqualified fixture gate for explicit fixture compositions.
    /// Every Octet validator and source-gate consumer rejects this value.
    #[doc(hidden)]
    pub fn new(consumer: &str) -> Result<Self> {
        let value = record(UNQUALIFIED_FIXTURE_GATE_LABEL, vec![
            string(UNQUALIFIED_FIXTURE_GATE_SCHEMA),
            record("evidence", vec![string("unqualified-fixture")]),
            record("octet-run", vec![string("none")]),
            record("consumer", vec![string(consumer)]),
        ]);
        let gate_ref = canonical_hash(&value)?;
        let validation_ref = canonical_hash(&record("octet-gate-fixture-validation-v1", vec![
            string(UNQUALIFIED_FIXTURE_GATE_SCHEMA),
            record("decision", vec![string("unqualified-fixture")]),
            record("fixture", vec![string(&gate_ref)]),
        ]))?;
        Ok(Self {
            value,
            gate_ref,
            validation_ref,
        })
    }

    pub fn value(&self) -> &IoValue {
        &self.value
    }

    pub fn gate_ref(&self) -> &str {
        &self.gate_ref
    }

    pub fn validation_ref(&self) -> &str {
        &self.validation_ref
    }
}
