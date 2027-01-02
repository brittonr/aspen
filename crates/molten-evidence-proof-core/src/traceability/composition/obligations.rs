//! Aggregate proof manifests: required obligations over one subject, and the coverage a passing
//! manifest proves.

use super::super::checks::*;
use super::super::encode::*;
use super::super::model::*;
use super::proofs::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const AGGREGATE_DIAGNOSTICS: &str = "aggregate proof diagnostics";

/// Composes obligations over one subject; a missing, duplicate, misdirected or wrongly decided
/// obligation denies the manifest.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn build_aggregate_manifest(input: &AggregateInput) -> Result<AggregateManifest> {
    validate_text(molten_preserves_core::view::FieldLabel("aggregate proof manifest id"), &input.manifest_id)?;
    crate::refs::validate_labeled_ref(
        &input.subject_ref,
        molten_preserves_core::view::FieldLabel("aggregate proof subject"),
    )?;
    ensure_count_at_most(CountLimit {
        count: input.obligations.len(),
        maximum: MAX_PROOF_OBLIGATIONS,
        label: "proof obligations",
    })?;
    let mut diagnostics = aggregate_diagnostics(input)?;
    diagnostics.sort();
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let mut obligations = input.obligations.clone();
    obligations.sort_by(|left, right| left.id.cmp(&right.id));
    let value = aggregate_manifest_value(input, &obligations, decision, &diagnostics)?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert_eq!(obligations.len(), input.obligations.len());
    Ok(AggregateManifest {
        decision: decision.to_owned(),
        manifest_id: input.manifest_id.clone(),
        subject_ref: input.subject_ref.clone(),
        obligations,
        diagnostics,
        manifest_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// Extracts requirement coverage from a passing aggregate proof manifest. A denied manifest, or one
/// carrying any diagnostic, yields a typed `aggregate-proof-denied` divergence instead of coverage.
// r[impl molten.evidence_gates.layered_proof_sound_composition]
pub fn coverage_from_aggregate_manifest<V>(
    manifest: &AggregateManifest<V>,
    target_presence: TargetPresence,
) -> Result<Vec<CoverageInput>> {
    if manifest.decision != "pass" || !manifest.diagnostics.is_empty() {
        return Err(KernelError::Divergence(Divergence {
            kind: "aggregate-proof-denied".to_owned(),
            step: None,
            expected: "pass".to_owned(),
            actual: manifest.decision.clone(),
            detail: format!("manifest {} diagnostics: {}", manifest.manifest_id, display_group(&manifest.diagnostics)),
        }));
    }
    let mut coverage = alloc::collections::BTreeMap::<String, CoverageInput>::new();
    let target = format!("aggregate-proof:{}", manifest.manifest_id);
    let command = "molten test traceability scan --receipt aggregate-proof".to_owned();
    let source = "aggregate-proof".to_owned();
    let has_artifact = crate::refs::is_content_ref(&manifest.manifest_ref);
    for obligation in &manifest.obligations {
        let Some(kind) = obligation.coverage_kind.as_deref() else {
            continue;
        };
        validate_coverage_kind(kind)?;
        let expected_decision = expected_decision_string(&obligation.class)?;
        for requirement_id in &obligation.requirement_ids {
            let entry = coverage.entry(requirement_id.clone()).or_insert_with(|| empty_coverage(requirement_id));
            let evidence = VerificationArtifact {
                target: target.clone(),
                command: command.clone(),
                artifact_ref: manifest.manifest_ref.clone(),
                artifact_refs: obligation.receipt_refs.clone(),
                target_exists: target_presence.is_present(),
                artifact_present: has_artifact,
                source: source.clone(),
                receipt_ref: Some(manifest.manifest_ref.clone()),
                expected_decision: expected_decision.clone(),
                receipt_diagnostics: Vec::new(),
            };
            match kind {
                "positive" => entry.positive.push(evidence),
                _ => entry.negative.push(evidence),
            }
        }
    }
    debug_assert_eq!(manifest.decision, "pass");
    debug_assert!(manifest.diagnostics.is_empty());
    Ok(coverage.into_values().collect())
}

fn expected_decision_string(class: &str) -> Result<String> {
    Ok(obligation_expected_decision(class)?.to_owned())
}

fn aggregate_diagnostics(input: &AggregateInput) -> Result<Vec<String>> {
    ensure_count_at_most(CountLimit {
        count: input.required_obligation_ids.len(),
        maximum: MAX_PROOF_OBLIGATIONS,
        label: "required proof obligations",
    })?;
    let obligation_diagnostics = checked_mul_count(CountOperands {
        left: input.obligations.len(),
        right: MAX_AGGREGATE_DIAGNOSTICS_PER_OBLIGATION,
        label: AGGREGATE_DIAGNOSTICS,
    })?;
    let with_missing = checked_add_count(CountOperands {
        left: obligation_diagnostics,
        right: 1,
        label: AGGREGATE_DIAGNOSTICS,
    })?;
    let max_diagnostics = checked_add_count(CountOperands {
        left: with_missing,
        right: input.required_obligation_ids.len(),
        label: AGGREGATE_DIAGNOSTICS,
    })?;
    let mut diagnostics = Vec::with_capacity(input.obligations.len().saturating_add(1));
    let mut sink = Sink::new(&mut diagnostics, max_diagnostics, AGGREGATE_DIAGNOSTICS);
    if input.obligations.is_empty() {
        sink.push("missing-obligations")?;
    }
    let mut ids = alloc::collections::BTreeSet::new();
    for obligation in &input.obligations {
        validate_obligation(obligation)?;
        if !ids.insert(obligation.id.clone()) {
            sink.push(format!("duplicate-obligation:{}", obligation.id))?;
        }
        if obligation.subject_ref != input.subject_ref {
            sink.push(format!("wrong-subject:{}", obligation.id))?;
        }
        if obligation.decision != obligation_expected_decision(&obligation.class)? {
            sink.push(format!("wrong-expected-decision:{}", obligation.id))?;
        }
    }
    for required in &input.required_obligation_ids {
        validate_text(molten_preserves_core::view::FieldLabel("required obligation id"), required)?;
        if !input.obligations.iter().any(|obligation| &obligation.id == required) {
            sink.push(format!("missing-child:{required}"))?;
        }
    }
    debug_assert!(diagnostics.len() <= max_diagnostics);
    debug_assert!(ids.len() <= input.obligations.len());
    Ok(diagnostics)
}

fn validate_obligation(obligation: &ObligationInput) -> Result<()> {
    validate_text(molten_preserves_core::view::FieldLabel("obligation id"), &obligation.id)?;
    validate_obligation_class(&obligation.class)?;
    crate::refs::validate_labeled_ref(
        &obligation.subject_ref,
        molten_preserves_core::view::FieldLabel("obligation subject"),
    )?;
    validate_ref_list("obligation prerequisite refs", &obligation.prerequisite_refs, MAX_RECEIPT_REFS)?;
    validate_ref_list("obligation receipt refs", &obligation.receipt_refs, MAX_RECEIPT_REFS)?;
    validate_decision(&obligation.decision)?;
    for requirement_id in &obligation.requirement_ids {
        validate_requirement_id(requirement_id)?;
    }
    if let Some(kind) = obligation.coverage_kind.as_ref() {
        validate_coverage_kind(kind)?;
    }
    validate_string_list("obligation caveats", &obligation.caveats, MAX_RECEIPT_REFS)
}

fn aggregate_manifest_value(
    input: &AggregateInput,
    obligations: &[ObligationInput],
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("aggregate-proof-manifest-v1", vec![
        molten_preserves_core::build::string(AGGREGATE_PROOF_MANIFEST_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("manifest-id", vec![molten_preserves_core::build::string(
            &input.manifest_id,
        )]),
        molten_preserves_core::build::record("subject", vec![molten_preserves_core::build::string(&input.subject_ref)]),
        molten_preserves_core::build::record("required", vec![molten_preserves_core::build::sequence(string_values(
            &input.required_obligation_ids,
        )?)]),
        molten_preserves_core::build::record("obligations", vec![molten_preserves_core::build::sequence(
            obligations.iter().map(obligation_value).collect::<Result<Vec<_>>>()?,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::sequence(
            string_values(diagnostics)?,
        )]),
        molten_preserves_core::build::record("caveats", vec![molten_preserves_core::build::sequence(vec![
            molten_preserves_core::build::string("aggregate proof manifests are evidence only"),
            molten_preserves_core::build::string("subsystem gates still control authority and side effects"),
        ])]),
    ]))
}

fn obligation_value(obligation: &ObligationInput) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("obligation", vec![
        molten_preserves_core::build::record("id", vec![molten_preserves_core::build::string(&obligation.id)]),
        molten_preserves_core::build::record("class", vec![molten_preserves_core::build::string(&obligation.class)]),
        molten_preserves_core::build::record("subject", vec![molten_preserves_core::build::string(
            &obligation.subject_ref,
        )]),
        molten_preserves_core::build::record("prerequisites", vec![molten_preserves_core::build::sequence(
            string_values(&obligation.prerequisite_refs)?,
        )]),
        molten_preserves_core::build::record("receipts", vec![molten_preserves_core::build::sequence(string_values(
            &obligation.receipt_refs,
        )?)]),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(
            &obligation.decision,
        )]),
        molten_preserves_core::build::record("requirements", vec![molten_preserves_core::build::sequence(
            string_values(&obligation.requirement_ids)?,
        )]),
        molten_preserves_core::build::record("coverage-kind", vec![molten_preserves_core::build::optional_ref_value(
            obligation.coverage_kind.as_deref(),
        )]),
        molten_preserves_core::build::record("caveats", vec![molten_preserves_core::build::sequence(string_values(
            &obligation.caveats,
        )?)]),
    ]))
}
