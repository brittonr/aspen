//! Canonical traceability manifest and verification-run receipt values.

use super::checks::*;
use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn manifest_value(
    decision: &str,
    entries: &[TraceabilityEntry],
    summary: &TraceabilitySummary,
    require_receipt_backed: bool,
) -> Result<molten_preserves_core::model::PackedValue> {
    validate_decision(decision)?;
    let entry_values = entries.iter().map(entry_value).collect::<Result<Vec<_>>>()?;
    debug_assert!(matches!(decision, "pass" | "deny"));
    debug_assert_eq!(entry_values.len(), entries.len());
    Ok(molten_preserves_core::build::record("requirement-traceability-manifest-v1", vec![
        molten_preserves_core::build::string(TRACEABILITY_MANIFEST_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("entries", vec![molten_preserves_core::build::sequence(entry_values)]),
        molten_preserves_core::build::record("summary", vec![summary_value(summary)?]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::record(
            "receipt-backed-required",
            vec![molten_preserves_core::build::bool_value(
                molten_preserves_core::build::BooleanAtom::from(require_receipt_backed),
            )],
        )]),
        status_checks(&[
            ("requirements-enumerated", !entries.is_empty()),
            ("positive-and-negative-required", true),
            ("stale-references-fail-closed", true),
            ("raw-coverage-claims-labeled", true),
            ("receipt-backed-policy-explicit", true),
        ]),
    ]))
}

/// `<checks [<check name pass|deny> ...]>`.
pub(super) fn status_checks(checks: &[(&str, bool)]) -> molten_preserves_core::model::PackedValue {
    let values = checks
        .iter()
        .map(|(name, is_passing)| {
            molten_preserves_core::build::record("check", vec![
                molten_preserves_core::build::string(name),
                molten_preserves_core::build::string(if *is_passing { "pass" } else { "deny" }),
            ])
        })
        .collect();
    molten_preserves_core::build::record("checks", vec![molten_preserves_core::build::sequence(values)])
}

pub(super) fn summary_value(summary: &TraceabilitySummary) -> Result<molten_preserves_core::model::PackedValue> {
    let groups = summary_groups(summary)
        .iter()
        .map(|(label, ids)| {
            Ok(molten_preserves_core::build::record(label, vec![molten_preserves_core::build::sequence(
                string_values(ids)?,
            )]))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(molten_preserves_core::build::record("summary", groups))
}

/// The summary groups in manifest order.
pub(super) fn summary_groups(summary: &TraceabilitySummary) -> [(&'static str, &[String]); 7] {
    [
        ("covered", summary.covered.as_slice()),
        ("exempt", summary.exempt.as_slice()),
        ("missing-positive", summary.missing_positive.as_slice()),
        ("missing-negative", summary.missing_negative.as_slice()),
        ("stale-reference", summary.stale_reference.as_slice()),
        ("unsupported", summary.unsupported.as_slice()),
        ("compatibility-only", summary.compatibility_only.as_slice()),
    ]
}

fn entry_value(entry: &TraceabilityEntry) -> Result<molten_preserves_core::model::PackedValue> {
    validate_text(molten_preserves_core::view::FieldLabel("entry requirement"), &entry.requirement_id)?;
    validate_kind(&entry.kind)?;
    debug_assert!(!entry.requirement_id.trim().is_empty());
    debug_assert!(!entry.kind.is_empty());
    Ok(molten_preserves_core::build::record("entry", vec![
        molten_preserves_core::build::record("requirement", vec![molten_preserves_core::build::string(
            &entry.requirement_id,
        )]),
        molten_preserves_core::build::record("source", vec![molten_preserves_core::build::string(&entry.source)]),
        molten_preserves_core::build::record("kind", vec![molten_preserves_core::build::string(&entry.kind)]),
        molten_preserves_core::build::record("changed", vec![molten_preserves_core::build::bool_value(
            molten_preserves_core::build::BooleanAtom::from(entry.changed),
        )]),
        molten_preserves_core::build::record("status", vec![molten_preserves_core::build::string(&entry.status)]),
        molten_preserves_core::build::record("positive", vec![molten_preserves_core::build::sequence(
            artifact_values(&entry.positive)?,
        )]),
        molten_preserves_core::build::record("negative", vec![molten_preserves_core::build::sequence(
            artifact_values(&entry.negative)?,
        )]),
        molten_preserves_core::build::record("exemption", vec![exemption_value(entry.exemption.as_ref())]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::sequence(
            entry.diagnostics.iter().map(molten_preserves_core::build::string).collect(),
        )]),
    ]))
}

fn artifact_values(evidence: &[VerificationArtifact]) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    let mut values = Vec::with_capacity(evidence.len());
    for item in evidence {
        validate_text(molten_preserves_core::view::FieldLabel("evidence target"), &item.target)?;
        values.push(artifact_value(item)?);
    }
    Ok(values)
}

fn artifact_value(item: &VerificationArtifact) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("evidence", vec![
        molten_preserves_core::build::record("target", vec![molten_preserves_core::build::string(&item.target)]),
        molten_preserves_core::build::record("command", vec![molten_preserves_core::build::string(&item.command)]),
        molten_preserves_core::build::record("artifact", vec![molten_preserves_core::build::string(
            &item.artifact_ref,
        )]),
        molten_preserves_core::build::record("artifacts", vec![molten_preserves_core::build::sequence(string_values(
            &item.artifact_refs,
        )?)]),
        molten_preserves_core::build::record("target-exists", vec![molten_preserves_core::build::bool_value(
            molten_preserves_core::build::BooleanAtom::from(item.target_exists),
        )]),
        molten_preserves_core::build::record("artifact-present", vec![molten_preserves_core::build::bool_value(
            molten_preserves_core::build::BooleanAtom::from(item.artifact_present),
        )]),
        molten_preserves_core::build::record("source", vec![molten_preserves_core::build::string(&item.source)]),
        molten_preserves_core::build::record("receipt", vec![molten_preserves_core::build::optional_ref_value(
            item.receipt_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("expected-decision", vec![molten_preserves_core::build::string(
            &item.expected_decision,
        )]),
    ]))
}

fn exemption_value(exemption: Option<&CoverageExemption>) -> molten_preserves_core::model::PackedValue {
    match exemption {
        Some(value) => molten_preserves_core::build::record("some", vec![
            molten_preserves_core::build::record("class", vec![molten_preserves_core::build::string(&value.class)]),
            molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::string(
                &value.evidence,
            )]),
        ]),
        None => molten_preserves_core::build::record("none", Vec::new()),
    }
}

/// Non-empty strings as a sequence of string values.
pub(super) fn string_values(values: &[String]) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    values
        .iter()
        .map(|value| {
            validate_text(molten_preserves_core::view::FieldLabel("summary item"), value)?;
            Ok(molten_preserves_core::build::string(value))
        })
        .collect()
}

/// The canonical verification-run receipt value for `input` with the given decision and
/// diagnostics, exactly as supplied (the builder derives them; parsers re-derive and compare).
pub fn verification_run_receipt_value(
    input: &VerificationRunInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("verification-run-receipt-v1", vec![
        molten_preserves_core::build::string(VERIFICATION_RUN_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("requirement", vec![molten_preserves_core::build::string(
            &input.requirement_id,
        )]),
        molten_preserves_core::build::record("coverage-kind", vec![molten_preserves_core::build::string(
            &input.coverage_kind,
        )]),
        molten_preserves_core::build::record("target", vec![molten_preserves_core::build::string(&input.target)]),
        molten_preserves_core::build::record("argv", vec![molten_preserves_core::build::sequence(string_values(
            &input.argv,
        )?)]),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(&input.profile_ref)]),
        molten_preserves_core::build::record("toolchains", vec![molten_preserves_core::build::sequence(
            string_values(&input.toolchain_refs)?,
        )]),
        molten_preserves_core::build::record("exit-status", vec![molten_preserves_core::model::PackedValue::from(
            input.exit_status,
        )]),
        molten_preserves_core::build::record("stdout", vec![molten_preserves_core::build::string(&input.stdout_ref)]),
        molten_preserves_core::build::record("stderr", vec![molten_preserves_core::build::string(&input.stderr_ref)]),
        molten_preserves_core::build::record("artifacts", vec![molten_preserves_core::build::sequence(string_values(
            &input.artifact_refs,
        )?)]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::sequence(
            string_values(diagnostics)?,
        )]),
    ]))
}
