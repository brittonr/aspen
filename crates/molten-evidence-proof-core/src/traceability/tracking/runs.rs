//! Verification-run receipts and the receipt-backed coverage derived from them.

use super::super::checks::*;
use super::super::encode::*;
use super::super::model::*;
use super::fields::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The canonical receipt of one verification run; its decision and run diagnostics are derived
/// from the run's own facts.
pub fn build_verification_run_receipt(input: &VerificationRunInput) -> Result<VerificationRunReceipt> {
    validate_requirement_id(&input.requirement_id)?;
    validate_coverage_kind(&input.coverage_kind)?;
    validate_text(molten_preserves_core::view::FieldLabel("verification target"), &input.target)?;
    validate_string_list("verification argv", &input.argv, MAX_RECEIPT_ARGS)?;
    crate::refs::validate_labeled_ref(
        &input.profile_ref,
        molten_preserves_core::view::FieldLabel("verification profile"),
    )?;
    validate_ref_list("verification toolchain refs", &input.toolchain_refs, MAX_RECEIPT_REFS)?;
    crate::refs::validate_labeled_ref(
        &input.stdout_ref,
        molten_preserves_core::view::FieldLabel("verification stdout"),
    )?;
    crate::refs::validate_labeled_ref(
        &input.stderr_ref,
        molten_preserves_core::view::FieldLabel("verification stderr"),
    )?;
    validate_ref_list("verification artifact refs", &input.artifact_refs, MAX_RECEIPT_REFS)?;
    let mut diagnostics = run_diagnostics(&input.coverage_kind, input.exit_status, &input.artifact_refs)?;
    diagnostics.sort();
    let decision = if diagnostics.is_empty() {
        expected_decision(&input.coverage_kind)?
    } else {
        "deny"
    };
    let value = verification_run_receipt_value(input, decision, &diagnostics)?;
    debug_assert!(matches!(decision, "pass" | "deny"));
    debug_assert!(input.artifact_refs.len() <= MAX_RECEIPT_REFS);
    Ok(VerificationRunReceipt {
        decision: decision.to_owned(),
        requirement_id: input.requirement_id.clone(),
        coverage_kind: input.coverage_kind.clone(),
        target: input.target.clone(),
        argv: input.argv.clone(),
        profile_ref: input.profile_ref.clone(),
        toolchain_refs: input.toolchain_refs.clone(),
        exit_status: input.exit_status,
        stdout_ref: input.stdout_ref.clone(),
        stderr_ref: input.stderr_ref.clone(),
        artifact_refs: input.artifact_refs.clone(),
        diagnostics,
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

pub fn parse_verification_run_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<VerificationRunReceipt> {
    let fields = crate::packed::fields(value, "verification-run-receipt-v1", VERIFICATION_RUN_RECEIPT_ARITY)
        .ok_or_else(|| KernelError::invalid("expected <verification-run-receipt-v1 ...>"))?;
    require_schema(
        &fields[0],
        VERIFICATION_RUN_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("verification run receipt"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision)?;
    let requirement_id = record_string(&fields[2], "requirement")?;
    validate_requirement_id(&requirement_id)?;
    let coverage_kind = record_string(&fields[3], "coverage-kind")?;
    validate_coverage_kind(&coverage_kind)?;
    let target = record_string(&fields[4], "target")?;
    validate_text(molten_preserves_core::view::FieldLabel("verification target"), &target)?;
    let argv = record_string_sequence(&fields[5], "argv")?;
    ensure_count_at_most(CountLimit {
        count: argv.len(),
        maximum: MAX_RECEIPT_ARGS,
        label: "verification argv",
    })?;
    let receipt = VerificationRunReceipt {
        profile_ref: record_ref(&fields[6], "profile")?,
        toolchain_refs: record_ref_sequence(&fields[7], "toolchains")?,
        exit_status: record_i64(&fields[8], "exit-status")?,
        stdout_ref: record_ref(&fields[9], "stdout")?,
        stderr_ref: record_ref(&fields[10], "stderr")?,
        artifact_refs: record_ref_sequence(&fields[11], "artifacts")?,
        diagnostics: record_string_sequence(&fields[12], "diagnostics")?,
        decision,
        requirement_id,
        coverage_kind,
        target,
        argv,
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        value: value.clone(),
    };
    validate_receipt_decision(&receipt)?;
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(receipt.argv.len() <= MAX_RECEIPT_ARGS);
    Ok(receipt)
}

/// Positive and negative coverage per requirement from verification-run receipts.
// r[impl molten.testing.receipt_driven_traceability.coverage_derivation]
pub fn coverage_from_verification_receipts(sources: &[ReceiptCoverageSource]) -> Result<Vec<CoverageInput>> {
    let mut coverage = alloc::collections::BTreeMap::<String, CoverageInput>::new();
    for source in sources {
        let receipt = parse_verification_run_receipt(&source.value)?;
        let evidence = artifact_from_receipt(&receipt, source.target_exists);
        let entry = coverage
            .entry(receipt.requirement_id.clone())
            .or_insert_with(|| empty_coverage(&receipt.requirement_id));
        match receipt.coverage_kind.as_str() {
            "positive" => entry.positive.push(evidence),
            "negative" => entry.negative.push(evidence),
            other => return Err(KernelError::invalid(format!("unsupported coverage kind {other}"))),
        }
    }
    Ok(coverage.into_values().collect())
}

/// Merges coverage of the same requirement; a later exemption replaces an earlier one.
pub fn merge_coverage_inputs(inputs: Vec<CoverageInput>) -> Result<Vec<CoverageInput>> {
    let mut coverage = alloc::collections::BTreeMap::<String, CoverageInput>::new();
    for input in inputs {
        validate_text(molten_preserves_core::view::FieldLabel("coverage requirement"), &input.requirement_id)?;
        let entry = coverage
            .entry(input.requirement_id.clone())
            .or_insert_with(|| empty_coverage(&input.requirement_id));
        entry.positive.extend(input.positive);
        entry.negative.extend(input.negative);
        if input.exemption.is_some() {
            entry.exemption = input.exemption;
        }
    }
    Ok(coverage.into_values().collect())
}

/// Inputs for constructing a compatibility-mode verification artifact without a receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityArtifactInput {
    pub target: String,
    pub command: String,
    pub artifact_ref: String,
    pub target_presence: TargetPresence,
}

/// Raw coverage evidence for a target with no verification-run receipt.
pub fn compatibility_artifact(input: CompatibilityArtifactInput) -> VerificationArtifact {
    VerificationArtifact {
        artifact_refs: vec![input.artifact_ref.clone()],
        target: input.target,
        command: input.command,
        artifact_ref: input.artifact_ref,
        target_exists: input.target_presence.is_present(),
        artifact_present: true,
        source: "compatibility".to_owned(),
        receipt_ref: None,
        expected_decision: "compatibility".to_owned(),
        receipt_diagnostics: Vec::new(),
    }
}

/// The run-validity diagnostics a receipt with these facts must carry; empty only for a valid run.
fn run_diagnostics(coverage_kind: &str, exit_status: i64, artifact_refs: &[String]) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let is_success = exit_status == 0;
    match coverage_kind {
        "positive" if !is_success => diagnostics.push("positive-run-exited-nonzero".to_owned()),
        "negative" if is_success => diagnostics.push("negative-run-did-not-deny".to_owned()),
        "positive" | "negative" => {}
        other => return Err(KernelError::invalid(format!("unsupported coverage kind {other}"))),
    }
    if artifact_refs.is_empty() {
        diagnostics.push("missing-produced-artifact-ref".to_owned());
    }
    Ok(diagnostics)
}

// r[impl molten.testing.receipt_driven_traceability.coverage_derivation]
fn validate_receipt_decision(receipt: &VerificationRunReceipt) -> Result<()> {
    // Diagnostics are derived from the receipt's own facts, so a receipt cannot drop one to look valid.
    if receipt.diagnostics != run_diagnostics(&receipt.coverage_kind, receipt.exit_status, &receipt.artifact_refs)? {
        return Err(KernelError::invalid(
            "verification receipt diagnostics do not match its coverage kind, exit status and artifacts",
        ));
    }
    let expected = if receipt.diagnostics.is_empty() {
        expected_decision(&receipt.coverage_kind)?
    } else {
        "deny"
    };
    if receipt.decision == expected {
        debug_assert_eq!(receipt.decision, expected);
        debug_assert!(matches!(expected, "pass" | "deny"));
        Ok(())
    } else {
        Err(KernelError::invalid(format!(
            "verification receipt decision {} does not match expected {expected}",
            receipt.decision
        )))
    }
}

fn artifact_from_receipt<V>(receipt: &VerificationRunReceipt<V>, target_exists: bool) -> VerificationArtifact {
    // The receipt's own hash is not a produced artifact, and an empty artifact list proves no presence.
    VerificationArtifact {
        target: receipt.target.clone(),
        command: receipt.argv.join(" "),
        artifact_ref: receipt.artifact_refs.first().cloned().unwrap_or_default(),
        artifact_refs: receipt.artifact_refs.clone(),
        target_exists,
        artifact_present: !receipt.artifact_refs.is_empty()
            && receipt.artifact_refs.iter().all(|reference| crate::refs::is_content_ref(reference)),
        source: "verification-run-receipt".to_owned(),
        receipt_ref: Some(receipt.receipt_ref.clone()),
        expected_decision: receipt.decision.clone(),
        receipt_diagnostics: receipt.diagnostics.clone(),
    }
}
