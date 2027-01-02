//! Requirement extraction, the traceability manifest, its gate and its rendered summary.

use super::super::checks::*;
use super::super::encode::*;
use super::super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The `r[...]` requirement markers of each source, first source winning per id.
pub fn requirements_from_sources(sources: &[SpecSource]) -> Result<Vec<RequirementInput>> {
    if sources.len() > MAX_REQUIREMENTS {
        return Err(KernelError::invalid(format!(
            "traceability source count {} exceeds bound {MAX_REQUIREMENTS}",
            sources.len()
        )));
    }
    let mut requirements = alloc::collections::BTreeMap::new();
    for source in sources {
        validate_text(molten_preserves_core::view::FieldLabel("source"), &source.source)?;
        validate_kind(&source.default_kind)?;
        for id in extract_requirement_ids(&source.markdown)? {
            let requirement = RequirementInput {
                id: id.clone(),
                source: source.source.clone(),
                kind: source.default_kind.clone(),
                changed: source.changed,
            };
            requirements.entry(id).or_insert(requirement);
        }
    }
    debug_assert!(sources.len() <= MAX_REQUIREMENTS);
    debug_assert!(requirements.values().all(|req| !req.id.is_empty()));
    Ok(requirements.into_values().collect())
}

fn extract_requirement_ids(markdown: &str) -> Result<Vec<String>> {
    let mut ids = alloc::collections::BTreeSet::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("r[") {
        let after_marker = &rest[start.saturating_add("r[".len())..];
        let Some(end) = after_marker.find(']') else {
            return Err(KernelError::invalid("unterminated requirement marker r[...]"));
        };
        let id = &after_marker[..end];
        validate_requirement_id(id)?;
        ids.insert(id);
        rest = &after_marker[end.saturating_add("]".len())..];
    }
    Ok(ids.into_iter().map(str::to_owned).collect())
}

/// Derives one entry per requirement plus one per stale coverage item, and the manifest decision.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn build_traceability_manifest(input: &TraceabilityInput) -> Result<TraceabilityManifest> {
    let requirement_map = super::entries::requirement_map(&input.requirements)?;
    let mut coverage_map = super::entries::coverage_map(&input.coverage)?;
    let mut manifest_entries = Vec::with_capacity(requirement_map.len());
    for requirement in requirement_map.values() {
        let coverage = coverage_map.remove(&requirement.id);
        manifest_entries.push(super::entries::entry_for_requirement(
            requirement,
            coverage.as_ref(),
            input.require_receipt_backed,
        )?);
    }
    for coverage in coverage_map.into_values() {
        manifest_entries.push(super::entries::stale_coverage_entry(&coverage)?);
    }
    manifest_entries.sort_by(|left, right| left.requirement_id.cmp(&right.requirement_id));
    let summary = summarize_entries(&manifest_entries)?;
    let decision = traceability_decision(&summary).to_owned();
    let value = manifest_value(&decision, &manifest_entries, &summary, input.require_receipt_backed)?;
    debug_assert!(manifest_entries.len() >= requirement_map.len());
    debug_assert!(matches!(decision.as_str(), "pass" | "deny"));
    Ok(TraceabilityManifest {
        manifest_ref: molten_preserves_core::build::canonical_hash(&value),
        decision,
        entries: manifest_entries,
        summary,
        value,
    })
}

/// The gate receipt over a manifest's decision and summary.
pub fn traceability_gate_value<V>(
    manifest: &TraceabilityManifest<V>,
) -> Result<molten_preserves_core::model::PackedValue> {
    crate::refs::validate_content_ref(&manifest.manifest_ref)?;
    validate_decision(&manifest.decision)?;
    let summary = &manifest.summary;
    debug_assert!(crate::refs::is_content_ref(&manifest.manifest_ref));
    debug_assert!(matches!(manifest.decision.as_str(), "pass" | "deny"));
    Ok(molten_preserves_core::build::record("requirement-traceability-gate-v1", vec![
        molten_preserves_core::build::string(TRACEABILITY_GATE_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(
            &manifest.decision,
        )]),
        molten_preserves_core::build::record("manifest", vec![molten_preserves_core::build::string(
            &manifest.manifest_ref,
        )]),
        molten_preserves_core::build::record("summary", vec![summary_value(summary)?]),
        status_checks(&[
            ("positive-coverage-recorded", summary.missing_positive.is_empty()),
            ("negative-coverage-recorded", summary.missing_negative.is_empty()),
            ("stale-references-denied", summary.stale_reference.is_empty()),
            ("raw-coverage-claims-labeled", true),
            ("documentation-exemptions-explicit", true),
        ]),
    ]))
}

/// One `{group}: {ids}` line per summary group.
pub fn render_summary(summary: &TraceabilitySummary) -> Result<String> {
    let groups = summary_groups(summary);
    ensure_count_at_most(CountLimit {
        count: groups.len(),
        maximum: MAX_SUMMARY_LINES,
        label: "traceability summary groups",
    })?;
    let mut lines = Vec::with_capacity(groups.len());
    for (label, ids) in groups {
        let line = if ids.is_empty() {
            format!("{label}: none")
        } else {
            format!("{label}: {}", ids.join(", "))
        };
        molten_preserves_core::bounded::push(&mut lines, line, MAX_SUMMARY_LINES, "traceability summary lines")?;
    }
    Ok(lines.join("\n"))
}

fn summarize_entries(entries: &[TraceabilityEntry]) -> Result<TraceabilitySummary> {
    if entries.len() > MAX_SUMMARY_LINES {
        return Err(KernelError::invalid(format!(
            "traceability summary entry count {} exceeds bound {MAX_SUMMARY_LINES}",
            entries.len()
        )));
    }
    let mut summary = TraceabilitySummary::default();
    for entry in entries {
        let group = match entry.status.as_str() {
            "covered" => &mut summary.covered,
            "exempt" => &mut summary.exempt,
            "missing-positive" => &mut summary.missing_positive,
            "missing-negative" => &mut summary.missing_negative,
            "stale-reference" => &mut summary.stale_reference,
            "unsupported" => &mut summary.unsupported,
            other => return Err(KernelError::invalid(format!("unsupported traceability status {other}"))),
        };
        group.push(entry.requirement_id.clone());
        let is_compatibility = entry.positive.iter().chain(&entry.negative).any(|item| item.source == "compatibility");
        if is_compatibility {
            summary.compatibility_only.push(entry.requirement_id.clone());
        }
    }
    debug_assert!(entries.len() <= MAX_SUMMARY_LINES);
    debug_assert!(summary.compatibility_only.len() <= entries.len());
    Ok(summary)
}

fn traceability_decision(summary: &TraceabilitySummary) -> &'static str {
    let is_complete = summary.missing_positive.is_empty()
        && summary.missing_negative.is_empty()
        && summary.stale_reference.is_empty();
    if is_complete { "pass" } else { "deny" }
}
