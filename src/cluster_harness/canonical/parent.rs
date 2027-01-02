use super::*;

// r[impl molten.testing.receipt_first_cluster_harness.cli_receipt_surface]
// r[impl molten.testing.fixture_driven_cluster_execution.observation_gate]
pub fn build_parent(input: &ParentInput) -> crate::failures::Result<ParentReceipt> {
    let bound_refs = [
        &input.fixture_ref,
        &input.command_plan_ref,
        &input.local_plan_ref,
        &input.local_run_ref,
        &input.lifecycle_ref,
        &input.drift_summary_ref,
        &input.cleanup_ref,
    ];
    for reference in bound_refs {
        crate::codec::validate_content_ref(reference)?;
    }
    validate_refs("cluster run child receipt", &input.child_receipt_refs)?;
    validate_refs("cluster run diagnostic log", &input.diagnostic_log_refs)?;
    validate_non_empty_strings("cluster run required artifact kind", &input.required_artifact_kinds)?;
    validate_non_empty_strings("cluster run observed artifact kind", &input.observed_artifact_kinds)?;
    validate_non_empty_strings("cluster run caveat", &input.caveats)?;

    let diagnostics = parent_diagnostics(input);
    let is_all_required_kinds_observed =
        !diagnostics.iter().any(|diagnostic| diagnostic.contains("missing-required-artifact-kind"));
    let decision = if diagnostics.is_empty() {
        PASS_DECISION
    } else {
        DENY_DECISION
    }
    .to_string();
    let value = crate::codec::record("cluster-harness-run-v1", vec![
        crate::codec::string(CLUSTER_RUN_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(&decision)]),
        crate::codec::record("fixture", vec![crate::codec::string(&input.fixture_ref)]),
        crate::codec::record("command-plan", vec![crate::codec::string(&input.command_plan_ref)]),
        crate::codec::record("local-plan", vec![crate::codec::string(&input.local_plan_ref)]),
        crate::codec::record("local-run", vec![crate::codec::string(&input.local_run_ref)]),
        crate::codec::record("lifecycle", vec![crate::codec::string(&input.lifecycle_ref)]),
        crate::codec::record("drift-summary", vec![crate::codec::string(&input.drift_summary_ref)]),
        crate::codec::record("cleanup", vec![crate::codec::string(&input.cleanup_ref)]),
        crate::codec::record("child-receipts", vec![refs_sequence(&input.child_receipt_refs)]),
        crate::codec::record("diagnostic-logs", vec![refs_sequence(&input.diagnostic_log_refs)]),
        crate::codec::record("required-artifact-kinds", vec![strings_sequence(&input.required_artifact_kinds)]),
        crate::codec::record("observed-artifact-kinds", vec![strings_sequence(&input.observed_artifact_kinds)]),
        crate::codec::record("diagnostics", vec![strings_sequence(&diagnostics)]),
        crate::codec::record("caveats", vec![strings_sequence(&input.caveats)]),
        crate::codec::checks_value(&[
            ("child-receipts-bound", status(!input.child_receipt_refs.is_empty())),
            ("required-artifact-kinds-observed", status(is_all_required_kinds_observed)),
            ("unsupported-is-not-pass", status(!input.unsupported_pass_claim)),
            ("logs-diagnostic-only", PASS_DECISION),
        ]),
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == PASS_DECISION, diagnostics.is_empty());
    Ok(ParentReceipt {
        decision,
        diagnostics,
        receipt_ref,
        value,
    })
}

pub(super) fn parent_diagnostics(input: &ParentInput) -> Vec<String> {
    let mut diagnostics = input.diagnostics.clone();
    if input.unsupported_pass_claim {
        diagnostics.push("cluster-run-unsupported-pass-claim".to_string());
    }
    for required in &input.required_artifact_kinds {
        if !input.observed_artifact_kinds.contains(required) {
            diagnostics.push(format!("cluster-run-missing-required-artifact-kind:{required}"));
        }
    }
    if input.child_receipt_refs.is_empty() {
        diagnostics.push("cluster-run-missing-child-receipts".to_string());
    }
    diagnostics.sort();
    diagnostics.dedup();
    diagnostics
}

// r[impl molten.testing.receipt_first_cluster_harness.run_artifact_directory]
// r[impl molten.testing.receipt_first_cluster_harness.failure_triage]
pub fn run_verification_value(
    index_ref: &str,
    assessment: &molten_core::cluster_harness::RunDirectoryAssessment,
) -> crate::failures::Result<RunVerificationReceipt> {
    crate::codec::validate_content_ref(index_ref)?;
    let divergence = first_divergence_value(assessment.first_divergence.as_ref());
    let value = crate::codec::record("cluster-run-verification-v1", vec![
        crate::codec::string(VERIFICATION_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(&assessment.decision)]),
        crate::codec::record("artifact-index", vec![crate::codec::string(index_ref)]),
        crate::codec::record("diagnostics", vec![strings_sequence(&assessment.diagnostics)]),
        crate::codec::record("first-divergence", vec![divergence]),
        crate::codec::record("evidence-scope", vec![crate::codec::string(DIAGNOSTIC_ONLY)]),
        crate::codec::checks_value(&[
            ("offline-content-verification", status(assessment.decision == PASS_DECISION)),
            ("first-divergence-diagnostic-only", PASS_DECISION),
        ]),
    ]);
    let verification_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!verification_ref.is_empty());
    debug_assert!(!assessment.decision.is_empty());
    Ok(RunVerificationReceipt {
        decision: assessment.decision.clone(),
        diagnostics: assessment.diagnostics.clone(),
        verification_ref,
        value,
    })
}

pub fn artifact_decision(value: &IoValue, artifact_kind: &str) -> crate::failures::Result<Option<String>> {
    let (record_label, arity) = match artifact_kind {
        CLUSTER_RUN_KIND => ("cluster-harness-run-v1", CLUSTER_RUN_RECORD_ARITY),
        LOCAL_PLAN_KIND => ("local-multiprocess-plan-v1", LOCAL_PLAN_RECORD_ARITY),
        LOCAL_EXECUTABLE_RUN_KIND => ("local-multiprocess-executable-run-v1", LOCAL_EXECUTABLE_RUN_RECORD_ARITY),
        CLUSTER_LIFECYCLE_KIND => ("cluster-lifecycle-run-v1", CLUSTER_LIFECYCLE_RECORD_ARITY),
        CHILD_PROCESS_KIND => ("cluster-harness-child-process-v1", CHILD_PROCESS_RECORD_ARITY),
        CLEANUP_KIND => ("cluster-harness-cleanup-v1", CLEANUP_RECORD_ARITY),
        _ => return Ok(None),
    };
    let fields = crate::codec::simple_record_fields(value, record_label, arity)?;
    let decision_value = crate::codec::value_to_iovalue(&fields[1]);
    let decision = crate::codec::simple_record_fields(&decision_value, "decision", 1)?;
    Ok(Some(crate::codec::required_string_field(&decision[0], "cluster artifact decision")?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextDomain<'a>(pub &'a str);

pub fn content_ref_for_text(domain: TextDomain<'_>, text: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.0.as_bytes());
    hasher.update(&[0]);
    hasher.update(text.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

pub(super) fn first_divergence_value(divergence: Option<&molten_core::cluster_harness::FirstDivergence>) -> IoValue {
    let Some(divergence) = divergence else {
        return crate::codec::record("none", Vec::new());
    };
    crate::codec::record("first-divergence", vec![
        crate::codec::record("path", vec![crate::codec::string(&divergence.relative_path)]),
        crate::codec::record("artifact-kind", vec![crate::codec::string(&divergence.artifact_kind)]),
        crate::codec::record("expected", vec![crate::codec::string(&divergence.expected)]),
        crate::codec::record("observed", vec![crate::codec::string(&divergence.observed)]),
        crate::codec::record("reason", vec![crate::codec::string(&divergence.reason)]),
        crate::codec::record("evidence-scope", vec![crate::codec::string(DIAGNOSTIC_ONLY)]),
    ])
}

pub(super) fn refs_sequence(refs: &[String]) -> IoValue {
    crate::codec::sequence(refs.iter().map(crate::codec::string).collect())
}

pub(super) fn strings_sequence(values: &[String]) -> IoValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

pub(super) fn validate_refs(label: &str, refs: &[String]) -> crate::failures::Result<()> {
    for reference in refs {
        crate::codec::validate_content_ref(reference).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("invalid {label} ref {reference}: {error}"))
        })?;
    }
    Ok(())
}

pub(super) fn validate_non_empty_strings(label: &str, values: &[String]) -> crate::failures::Result<()> {
    if values.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!("{label} values must not be empty")));
    }
    if values.iter().any(|value| value.trim().is_empty() || value.trim() != value) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{label} values must be non-empty and unpadded"
        )));
    }
    Ok(())
}

pub(super) fn status(condition: bool) -> &'static str {
    if condition { PASS_DECISION } else { DENY_DECISION }
}

pub fn no_divergence_marker() -> &'static str {
    NONE_VALUE
}
