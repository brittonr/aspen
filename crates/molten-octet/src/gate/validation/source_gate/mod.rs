use super::super::*;

/// Validates receipt content only. The caller must separately authenticate its exact producer
/// binding. Unlike workspace validation, this does not inspect the startup machine's current
/// directory.
pub fn validate_produced_octet_gate_receipt(value: &IoValue) -> Result<String> {
    let parsed = parse_octet_gate_receipt(value)?;
    let mut checks = Vec::new();
    let mut diagnostics = Vec::new();
    check_receipt_basics(&parsed, &mut checks, &mut diagnostics);
    if checks.iter().any(|check| check.status != "pass") {
        return Err(MoltenError::invalid_harness(format!("produced Octet gate denied: {}", diagnostics.join("; "))));
    }
    Ok(parsed.receipt_ref)
}

/// Validates a source-gate receipt against the Octet configuration this executable was built from.
///
/// In-node consumers (node control gate, scan-mode startup), rewrites and remote job admission use
/// it; it reads no workspace file at run time.
pub fn validate_octet_source_gate(input: &OctetSourceGateValidationInput) -> Result<OctetSourceGateValidation> {
    validate_source_gate_against(input, &Ok(built_workspace()))
}

/// Validates a source-gate receipt against the root `Cargo.toml` and `dylint.toml` of
/// `candidate_root`, the tree a release promotion names and whose source closure it also checks.
// r[impl molten.octet_source_gate_receipt_validation.spec.candidate_workspace_identity]
pub fn validate_octet_candidate_source_gate(
    input: &OctetSourceGateValidationInput,
    candidate_root: &cap_std::fs::Dir,
) -> Result<OctetSourceGateValidation> {
    validate_source_gate_against(input, &capture_workspace_in(candidate_root))
}

pub(in super::super) fn validate_source_gate_against(
    input: &OctetSourceGateValidationInput,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
) -> Result<OctetSourceGateValidation> {
    let mut checks = Vec::new();
    let mut diagnostics = Vec::new();
    let setup = prepare_source_validation(input, workspace, &mut checks, &mut diagnostics)?;
    let requirement_value = octet_source_gate_requirement_value(
        &input.consumer,
        &input.subject_ref,
        &setup.source_scope,
        setup.expected.as_ref(),
        &checks,
    );
    let requirement_ref = canonical_hash(&requirement_value)?;
    let parsed = parse_source_receipt(input.receipt_value.as_ref(), &mut checks, &mut diagnostics);
    let validation_refs = validate_source_receipt(
        ReceiptCheckInput {
            parsed: parsed.as_ref(),
            expected: setup.expected.as_ref(),
            source_scope: &setup.source_scope,
        },
        &mut checks,
        &mut diagnostics,
    );
    let gate_receipt_ref = validation_refs.receipt_ref.clone();
    let decision = if checks.iter().all(|check| check.status == "pass") {
        "pass"
    } else {
        "deny"
    };
    let value = octet_source_gate_validation_value(OctetSourceGateValidationValueInput {
        decision,
        requirement_ref: &requirement_ref,
        gate_receipt_ref: gate_receipt_ref.as_deref(),
        policy_ref: validation_refs.policy_ref.as_deref(),
        status_ref: validation_refs.status_ref.as_deref(),
        summary_ref: validation_refs.summary_ref.as_deref(),
        findings_ref: validation_refs.findings_ref.as_deref(),
        object_corpus_ref: validation_refs.object_corpus_ref.as_deref(),
        fingerprint_ref: validation_refs.fingerprint_ref.as_deref(),
        counts: &validation_refs.counts,
        diagnostics: &diagnostics,
        checks: &checks,
    });
    let validation_ref = canonical_hash(&value)?;
    Ok(OctetSourceGateValidation {
        decision: decision.to_string(),
        requirement_ref,
        validation_ref,
        gate_receipt_ref,
        value,
        diagnostics,
    })
}

pub(in super::super) fn normalized_source_scope(input: &OctetSourceGateValidationInput) -> Result<Vec<String>> {
    if input.source_scope.is_empty() {
        return default_source_scope(&input.consumer);
    }
    let mut scope = input.source_scope.clone();
    scope.sort();
    scope.dedup();
    Ok(scope)
}

pub(in super::super) fn prepare_source_validation(
    input: &OctetSourceGateValidationInput,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Result<SourceSetup> {
    let source_scope = normalized_source_scope(input)?;
    let is_consumer_supported = SOURCE_GATE_CONSUMERS.iter().any(|consumer| consumer == &input.consumer.as_str());
    push_check(checks, "source-gate-consumer-supported", is_consumer_supported);
    if !is_consumer_supported {
        push_diagnostic(diagnostics, format!("unsupported octet source-gate consumer {}", input.consumer));
    }
    let is_subject_ref_valid = is_content_ref(&input.subject_ref);
    push_check(checks, "source-gate-subject-ref", is_subject_ref_valid);
    if !is_subject_ref_valid {
        push_diagnostic(diagnostics, format!("invalid octet source-gate subject ref {}", input.subject_ref));
    }
    let is_source_scope_supported = source_scope_in_configured_inventory(&source_scope);
    push_check(checks, "source-gate-source-scope-supported", is_source_scope_supported);
    if !is_source_scope_supported {
        push_diagnostic(
            diagnostics,
            format!("source scope is outside configured Octet source-gate coverage: {}", source_scope.join(", ")),
        );
    }
    let expected = expected_metadata_for_command(DEFAULT_GATE_COMMAND, workspace).ok();
    push_check(checks, "current-octet-metadata", expected.is_some());
    if expected.is_none() {
        push_diagnostic(diagnostics, "cannot derive current Octet workspace metadata".to_string());
    }
    Ok(SourceSetup { source_scope, expected })
}

pub(in super::super) fn parse_source_receipt(
    value: Option<&IoValue>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Option<ParsedOctetGateReceipt> {
    match value {
        Some(value) => match parse_octet_gate_receipt(value) {
            Ok(parsed) => {
                push_check(checks, "gate-receipt-present", true);
                push_check(checks, "gate-receipt-parse", true);
                Some(parsed)
            }
            Err(error) => {
                push_check(checks, "gate-receipt-parse", false);
                push_diagnostic(diagnostics, format!("invalid octet gate receipt: {error}"));
                None
            }
        },
        None => {
            push_check(checks, "gate-receipt-present", false);
            push_diagnostic(diagnostics, "missing octet gate receipt value".to_string());
            None
        }
    }
}

pub(in super::super) fn validate_source_receipt(
    input: ReceiptCheckInput<'_>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> ValidationRefs {
    let Some(parsed) = input.parsed else {
        push_missing_receipt_checks(checks);
        return ValidationRefs::default();
    };
    let refs = receipt_refs(parsed);
    check_receipt_basics(parsed, checks, diagnostics);
    check_receipt_freshness(parsed, input.expected, input.source_scope, checks, diagnostics);
    refs
}

pub(in super::super) fn receipt_refs(parsed: &ParsedOctetGateReceipt) -> ValidationRefs {
    ValidationRefs {
        counts: parsed.counts.clone(),
        receipt_ref: Some(parsed.receipt_ref.clone()),
        policy_ref: Some(parsed.policy_ref.clone()),
        status_ref: parsed.status_ref.clone(),
        summary_ref: parsed.summary_ref.clone(),
        findings_ref: parsed.findings_ref.clone(),
        object_corpus_ref: parsed.object_corpus_ref.clone(),
        fingerprint_ref: parsed.fingerprint_ref.clone(),
    }
}

pub(in super::super) fn check_receipt_basics(
    parsed: &ParsedOctetGateReceipt,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    let is_receipt_pass = parsed.decision == "pass";
    push_check(checks, "gate-receipt-pass", is_receipt_pass);
    if !is_receipt_pass {
        push_diagnostic(diagnostics, format!("octet gate receipt decision is {}", parsed.decision));
    }
    let has_strict_profile_checks = parsed_check_pass(parsed, "profile-supported")
        && parsed_check_pass(parsed, "strict-status-clean")
        && parsed_check_pass(parsed, "no-critical-findings");
    push_check(checks, "strict-profile-required", has_strict_profile_checks);
    if !has_strict_profile_checks {
        push_diagnostic(diagnostics, "octet gate receipt is not strict clean source-gate pass evidence".to_string());
    }
    let has_required_artifact_refs = parsed.command_ref.is_some()
        && parsed.status_ref.is_some()
        && parsed.summary_ref.is_some()
        && parsed.findings_ref.is_some()
        && parsed.object_corpus_ref.is_some()
        && parsed.fingerprint_ref.is_some();
    push_check(checks, "required-artifact-refs", has_required_artifact_refs);
    if !has_required_artifact_refs {
        push_diagnostic(diagnostics, "octet gate receipt is missing required artifact refs".to_string());
    }
    let has_canonical_artifact_refs = is_content_ref(&parsed.policy_ref)
        && parsed.command_ref.as_deref().is_some_and(is_content_ref)
        && parsed.status_ref.as_deref().is_some_and(is_content_ref)
        && parsed.summary_ref.as_deref().is_some_and(is_content_ref)
        && parsed.findings_ref.as_deref().is_some_and(is_content_ref)
        && parsed.object_corpus_ref.as_deref().is_some_and(is_content_ref)
        && parsed.fingerprint_ref.as_deref().is_some_and(is_content_ref);
    push_check(checks, "canonical-artifact-refs", has_canonical_artifact_refs);
    if !has_canonical_artifact_refs {
        push_diagnostic(diagnostics, "octet gate receipt has malformed canonical artifact refs".to_string());
    }
    let has_clean_finding_counts = parsed.counts.total == 0
        && parsed.counts.warnings == 0
        && parsed.counts.errors == 0
        && parsed.counts.critical == 0
        && parsed.counts.uncovered == 0;
    push_check(checks, "no-uncovered-findings", has_clean_finding_counts);
    if !has_clean_finding_counts {
        push_diagnostic(
            diagnostics,
            format!(
                "octet gate receipt has findings={} warnings={} errors={} critical={} uncovered={}",
                parsed.counts.total,
                parsed.counts.warnings,
                parsed.counts.errors,
                parsed.counts.critical,
                parsed.counts.uncovered
            ),
        );
    }
}

pub(in super::super) fn check_receipt_freshness(
    parsed: &ParsedOctetGateReceipt,
    expected: Option<&ExpectedMetadata>,
    source_scope: &[String],
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    let is_config_hash_current = expected
        .zip(parsed.config_hash.as_ref())
        .is_some_and(|(expected, actual)| expected.config_hash == *actual);
    let is_profile_hash_current = expected
        .zip(parsed.profile_hash.as_ref())
        .is_some_and(|(expected, actual)| expected.profile_hash == *actual);
    push_check(checks, "current-config-ref", is_config_hash_current);
    push_check(checks, "current-profile-ref", is_profile_hash_current);
    if !is_config_hash_current {
        push_diagnostic(diagnostics, "octet gate receipt config hash is stale or missing".to_string());
    }
    if !is_profile_hash_current {
        push_diagnostic(diagnostics, "octet gate receipt profile hash is stale or missing".to_string());
    }
    let has_scope_fingerprint_coverage = parsed.fingerprint_ref.as_deref().is_some_and(is_content_ref)
        && parsed.object_corpus_ref.as_deref().is_some_and(is_content_ref)
        && source_scope_in_configured_inventory(source_scope)
        && parsed_check_pass(parsed, "fingerprint-evidence-bound")
        && parsed_check_pass(parsed, "object-corpus-critical-paths")
        && parsed_check_pass(parsed, SOURCE_SCOPE_OBJECT_CORPUS_CHECK)
        && parsed_check_pass(parsed, "object-corpus-fingerprint");
    push_check(checks, "scope-fingerprint-coverage", has_scope_fingerprint_coverage);
    if !has_scope_fingerprint_coverage {
        push_diagnostic(
            diagnostics,
            "octet gate receipt lacks object-corpus/fingerprint coverage for required source scope".to_string(),
        );
    }
    let has_toolchain = parsed.toolchain.is_some();
    push_check(checks, "toolchain-bound", has_toolchain);
    if !has_toolchain {
        push_diagnostic(diagnostics, "octet gate receipt missing toolchain metadata".to_string());
    }
}

pub(in super::super) fn push_missing_receipt_checks(checks: &mut impl molten_preserves_core::bounded::VecSink<Check>) {
    push_check(checks, "gate-receipt-pass", false);
    push_check(checks, "strict-profile-required", false);
    push_check(checks, "required-artifact-refs", false);
    push_check(checks, "canonical-artifact-refs", false);
    push_check(checks, "no-uncovered-findings", false);
    push_check(checks, "current-config-ref", false);
    push_check(checks, "current-profile-ref", false);
    push_check(checks, "scope-fingerprint-coverage", false);
    push_check(checks, "toolchain-bound", false);
}
