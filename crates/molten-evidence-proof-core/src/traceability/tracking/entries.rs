//! Per-requirement traceability entries: coverage evidence validation and entry status.

use super::super::checks::*;
use super::super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const ENTRY_DIAGNOSTICS: &str = "traceability entry diagnostics";

pub(super) fn requirement_map(
    requirements: &[RequirementInput],
) -> Result<alloc::collections::BTreeMap<String, RequirementInput>> {
    if requirements.is_empty() {
        return Err(KernelError::invalid("traceability manifest requires requirements"));
    }
    if requirements.len() > MAX_REQUIREMENTS {
        return Err(KernelError::invalid(format!(
            "traceability requirement count {} exceeds bound {MAX_REQUIREMENTS}",
            requirements.len()
        )));
    }
    let mut map = alloc::collections::BTreeMap::new();
    for requirement in requirements {
        validate_requirement(requirement)?;
        if map.insert(requirement.id.clone(), requirement.clone()).is_some() {
            return Err(KernelError::invalid(format!("duplicate traceability requirement {}", requirement.id)));
        }
    }
    Ok(map)
}

pub(super) fn coverage_map(coverage: &[CoverageInput]) -> Result<alloc::collections::BTreeMap<String, CoverageInput>> {
    if coverage.len() > MAX_COVERAGE_ITEMS {
        return Err(KernelError::invalid(format!(
            "traceability coverage count {} exceeds bound {MAX_COVERAGE_ITEMS}",
            coverage.len()
        )));
    }
    let mut map = alloc::collections::BTreeMap::new();
    for entry in coverage {
        validate_text(molten_preserves_core::view::FieldLabel("coverage requirement"), &entry.requirement_id)?;
        if map.insert(entry.requirement_id.clone(), entry.clone()).is_some() {
            return Err(KernelError::invalid(format!(
                "duplicate traceability coverage entry {}",
                entry.requirement_id
            )));
        }
    }
    Ok(map)
}

/// The entry of one requirement: its evidence diagnostics and coverage status.
pub(super) fn entry_for_requirement(
    requirement: &RequirementInput,
    coverage: Option<&CoverageInput>,
    require_receipt_backed: bool,
) -> Result<TraceabilityEntry> {
    let mut diagnostics = Vec::new();
    let positive = coverage.map(|entry| entry.positive.clone()).unwrap_or_default();
    let negative = coverage.map(|entry| entry.negative.clone()).unwrap_or_default();
    let exemption = coverage.and_then(|entry| entry.exemption.clone());
    let mut sink = Sink::new(&mut diagnostics, MAX_TRACEABILITY_ENTRY_DIAGNOSTICS, ENTRY_DIAGNOSTICS);
    validate_artifact_list("positive", &positive, require_receipt_backed, &mut sink)?;
    validate_artifact_list("negative", &negative, require_receipt_backed, &mut sink)?;
    if let Some(exemption) = exemption.as_ref() {
        validate_exemption(exemption, &mut sink)?;
    }
    let mut entry = TraceabilityEntry {
        requirement_id: requirement.id.clone(),
        source: requirement.source.clone(),
        kind: requirement.kind.clone(),
        changed: requirement.changed,
        status: String::new(),
        diagnostics,
        positive,
        negative,
        exemption,
    };
    let is_coverage_required = requirement.changed || requirement.kind == "evidence";
    let (status, missing) = coverage_status(&entry, is_coverage_required);
    if let Some(diagnostic) = missing {
        molten_preserves_core::bounded::push(
            &mut entry.diagnostics,
            diagnostic.to_owned(),
            MAX_TRACEABILITY_ENTRY_DIAGNOSTICS,
            ENTRY_DIAGNOSTICS,
        )?;
    }
    entry.status = status.to_owned();
    debug_assert!(!entry.status.is_empty());
    debug_assert!(entry.diagnostics.len() <= MAX_TRACEABILITY_ENTRY_DIAGNOSTICS);
    Ok(entry)
}

/// The status of an entry with its evidence diagnostics, and the missing-coverage diagnostic that
/// status adds, if any.
fn coverage_status(entry: &TraceabilityEntry, is_coverage_required: bool) -> (&'static str, Option<&'static str>) {
    if entry.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("stale-")) {
        return ("stale-reference", None);
    }
    if entry.exemption.is_some() {
        return ("exempt", None);
    }
    if is_coverage_required && entry.positive.is_empty() {
        return ("missing-positive", Some("missing-positive-coverage"));
    }
    if is_coverage_required && entry.negative.is_empty() {
        return ("missing-negative", Some("missing-negative-coverage"));
    }
    if is_coverage_required || !entry.positive.is_empty() || !entry.negative.is_empty() {
        return ("covered", None);
    }
    ("unsupported", None)
}

/// The entry of coverage whose requirement is not in the manifest.
pub(super) fn stale_coverage_entry(coverage: &CoverageInput) -> Result<TraceabilityEntry> {
    let mut diagnostics = Vec::with_capacity(MAX_STATUS_DIAGNOSTICS);
    let mut sink = Sink::new(&mut diagnostics, MAX_TRACEABILITY_ENTRY_DIAGNOSTICS, ENTRY_DIAGNOSTICS);
    sink.push("stale-requirement-id")?;
    validate_artifact_list("positive", &coverage.positive, false, &mut sink)?;
    validate_artifact_list("negative", &coverage.negative, false, &mut sink)?;
    if let Some(exemption) = coverage.exemption.as_ref() {
        validate_exemption(exemption, &mut sink)?;
    }
    debug_assert!(!diagnostics.is_empty());
    debug_assert!(diagnostics.len() <= MAX_TRACEABILITY_ENTRY_DIAGNOSTICS);
    Ok(TraceabilityEntry {
        requirement_id: coverage.requirement_id.clone(),
        source: "<stale-coverage>".to_owned(),
        kind: "evidence".to_owned(),
        changed: false,
        status: "stale-reference".to_owned(),
        diagnostics,
        positive: coverage.positive.clone(),
        negative: coverage.negative.clone(),
        exemption: coverage.exemption.clone(),
    })
}

fn validate_artifact_list(
    label: &str,
    evidence: &[VerificationArtifact],
    require_receipt_backed: bool,
    sink: &mut Sink<'_>,
) -> Result<()> {
    if evidence.len() > MAX_COVERAGE_ITEMS {
        return Err(KernelError::invalid(format!(
            "traceability {label} evidence count {} exceeds bound {MAX_COVERAGE_ITEMS}",
            evidence.len()
        )));
    }
    let mut receipt_refs = alloc::collections::BTreeSet::new();
    for item in evidence {
        validate_text(molten_preserves_core::view::FieldLabel("evidence target"), &item.target)?;
        validate_text(molten_preserves_core::view::FieldLabel("evidence source"), &item.source)?;
        // Entry diagnostics are bounded by construction (`MAX_TRACEABILITY_ENTRY_DIAGNOSTICS` covers
        // every item's fixed and per-ref diagnostics), so the artifact-ref bound is the only refusal
        // an item can raise.
        ensure_count_at_most(CountLimit {
            count: item.artifact_refs.len(),
            maximum: MAX_RECEIPT_REFS,
            label: "evidence artifact refs",
        })?;
        for diagnostic in artifact_item_diagnostics(label, item, require_receipt_backed, &mut receipt_refs)? {
            sink.push(diagnostic)?;
        }
    }
    debug_assert!(evidence.len() <= MAX_COVERAGE_ITEMS);
    debug_assert!(receipt_refs.len() <= evidence.len());
    Ok(())
}

/// Every stale diagnostic of one evidence item, in the order the gate reports them.
fn artifact_item_diagnostics(
    label: &str,
    item: &VerificationArtifact,
    require_receipt_backed: bool,
    receipt_refs: &mut alloc::collections::BTreeSet<String>,
) -> Result<Vec<String>> {
    let target = &item.target;
    let mut found =
        Vec::with_capacity(item.artifact_refs.len().saturating_add(MAX_EVIDENCE_FIXED_DIAGNOSTICS_PER_ITEM));
    if !item.target_exists {
        found.push(format!("stale-{label}-target:{target}"));
    }
    if item.command.trim().is_empty() {
        found.push(format!("stale-{label}-command:{target}"));
    }
    if item.source == "compatibility" && require_receipt_backed {
        found.push(format!("stale-{label}-compatibility-only:{target}"));
    }
    if !item.artifact_present {
        found.push(format!("stale-{label}-artifact:{target}"));
    }
    if item.artifact_ref.trim().is_empty() {
        found.push(format!("stale-{label}-artifact-ref:{target}"));
    } else if let Some(issue) = ref_issue(&item.artifact_ref) {
        found.push(format!("stale-{label}-artifact-ref:{target}:{issue}"));
    }
    found.extend(
        item.artifact_refs
            .iter()
            .filter_map(|artifact_ref| ref_issue(artifact_ref))
            .map(|issue| format!("stale-{label}-artifact-ref:{target}:{issue}")),
    );
    found.extend(receipt_diagnostics(label, item, receipt_refs));
    let expected = expected_decision(label)?;
    if item.source != "compatibility" && item.expected_decision != expected {
        found.push(format!("stale-{label}-expected-decision:{target}:{}", item.expected_decision));
    }
    // r[impl molten.testing.receipt_driven_traceability.stale_receipt_denial]
    // A negative run's expected `deny` decision and an invalid run's `deny` share one string; the
    // receipt's run diagnostics tell them apart, and an invalid run never qualifies.
    found.extend(item.receipt_diagnostics.iter().map(|reason| format!("stale-{label}-invalid-run:{target}:{reason}")));
    debug_assert!(!target.trim().is_empty());
    debug_assert!(matches!(expected, "pass" | "deny"));
    Ok(found)
}

fn receipt_diagnostics(
    label: &str,
    item: &VerificationArtifact,
    receipt_refs: &mut alloc::collections::BTreeSet<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    match &item.receipt_ref {
        Some(receipt_ref) => {
            if !receipt_refs.insert(receipt_ref.clone()) {
                found.push(format!("stale-{label}-duplicate-receipt:{receipt_ref}"));
            }
            if let Some(issue) = ref_issue(receipt_ref) {
                found.push(format!("stale-{label}-receipt-ref:{}:{issue}", item.target));
            }
        }
        None if item.source != "compatibility" => {
            found.push(format!("stale-{label}-missing-receipt-ref:{}", item.target));
        }
        None => {}
    }
    found
}

fn validate_exemption(exemption: &CoverageExemption, sink: &mut Sink<'_>) -> Result<()> {
    validate_text(molten_preserves_core::view::FieldLabel("exemption class"), &exemption.class)?;
    validate_text(molten_preserves_core::view::FieldLabel("exemption evidence"), &exemption.evidence)?;
    if !matches!(exemption.class.as_str(), "documentation-only" | "operator-guidance" | "non-executable") {
        sink.push(format!("stale-exemption-class:{}", exemption.class))?;
    }
    Ok(())
}
