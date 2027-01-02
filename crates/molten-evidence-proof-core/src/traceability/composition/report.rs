//! Non-normative proof readbacks rendered over a traceability manifest.

use super::super::checks::*;
use super::super::model::*;
use super::proofs::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The per-requirement receipts, artifacts, diagnostics and caveats of a manifest.
pub fn build_verification_readback<V>(manifest: &TraceabilityManifest<V>) -> Result<VerificationReadback> {
    let mut entries = manifest.entries.iter().map(readback_entry).collect::<Result<Vec<_>>>()?;
    entries.sort_by(|left, right| left.requirement_id.cmp(&right.requirement_id));
    Ok(VerificationReadback {
        decision: manifest.decision.clone(),
        entries,
        caveats: vec![
            "summary is a rendered view over canonical traceability and proof receipts".to_owned(),
            "readbacks do not grant authority, policy, provenance, resource, transport, source-gate, retention, or destructive-operation trust".to_owned(),
        ],
    })
}

/// One `proof-readback` header line, the caveats, and six lines per requirement.
pub fn render_verification_readback(readback: &VerificationReadback) -> Result<String> {
    let mut lines = vec![format!("proof-readback decision={}", readback.decision)];
    for caveat in &readback.caveats {
        validate_text(molten_preserves_core::view::FieldLabel("readback caveat"), caveat)?;
        lines.push(format!("caveat: {caveat}"));
    }
    for entry in &readback.entries {
        validate_requirement_id(&entry.requirement_id)?;
        lines.push(format!("requirement {} status={}", entry.requirement_id, entry.status));
        lines.push(format!("  positive-receipts: {}", display_group(&entry.positive_receipt_refs)));
        lines.push(format!("  negative-receipts: {}", display_group(&entry.negative_receipt_refs)));
        lines.push(format!("  artifact-refs: {}", display_group(&entry.artifact_refs)));
        lines.push(format!("  diagnostics: {}", display_group(&entry.diagnostics)));
        lines.push(format!("  caveats: {}", display_group(&entry.caveats)));
    }
    Ok(lines.join("\n"))
}

fn readback_entry(entry: &TraceabilityEntry) -> Result<VerificationReadbackEntry> {
    let mut caveats = vec![
        "readback is non-normative".to_owned(),
        "canonical receipts control pass or deny".to_owned(),
    ];
    if entry.positive.iter().chain(&entry.negative).any(|evidence| evidence.source == "compatibility") {
        caveats.push("compatibility-only coverage must not be treated as receipt-backed proof".to_owned());
    }
    Ok(VerificationReadbackEntry {
        requirement_id: entry.requirement_id.clone(),
        status: entry.status.clone(),
        positive_receipt_refs: receipt_refs(&entry.positive),
        negative_receipt_refs: receipt_refs(&entry.negative),
        artifact_refs: artifact_refs_for_entry(entry)?,
        diagnostics: entry.diagnostics.clone(),
        caveats,
    })
}

fn receipt_refs(evidence: &[VerificationArtifact]) -> Vec<String> {
    evidence.iter().filter_map(|item| item.receipt_ref.clone()).collect()
}

fn artifact_refs_for_entry(entry: &TraceabilityEntry) -> Result<Vec<String>> {
    let mut refs = alloc::collections::BTreeSet::new();
    for artifact_ref in entry.positive.iter().chain(&entry.negative).flat_map(|evidence| &evidence.artifact_refs) {
        crate::refs::validate_labeled_ref(artifact_ref, molten_preserves_core::view::FieldLabel("readback artifact"))?;
        refs.insert(artifact_ref.clone());
    }
    Ok(refs.into_iter().collect())
}
