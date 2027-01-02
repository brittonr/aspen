//! Catalog summaries of every visible registry artifact and ledger entry.

use super::*;

const CLASSIFICATIONS: &str = "catalog classifications";

/// The visible summaries, registry artifacts first and then ledger-only entries, sorted by ref.
pub(super) fn collect(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    visibility: &VisibilityInput,
) -> Result<Vec<Summary>> {
    let hidden = molten_catalog_upgrades_core::inventory::hidden_set(visibility);
    let mut summaries = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for artifact in crate::objects::list_entries(registry_root, None)? {
        if hidden.contains(&artifact.artifact_ref) {
            continue;
        }
        crate::bounded::checked_count_sum(
            crate::bounded::CountSumBound {
                left: seen.len(),
                right: 1,
                maximum: MAX_CATALOG_ITEMS,
            },
            "catalog summary refs",
        )?;
        seen.insert(artifact.artifact_ref.clone());
        let summary = registry_entry(registry_root, ledger_root, artifact, visibility)?;
        crate::bounded::push(&mut summaries, summary, MAX_CATALOG_ITEMS, "catalog summaries")?;
    }
    if let Some(ledger_root) = ledger_root {
        seen.extend(hidden);
        push_ledger_entries(registry_root, ledger_root, &seen, visibility, &mut summaries)?;
    }
    summaries.sort_by(|left, right| left.artifact_ref.cmp(&right.artifact_ref));
    debug_assert!(summaries.len() <= MAX_CATALOG_ITEMS);
    debug_assert!(summaries.windows(2).all(|pair| pair[0].artifact_ref <= pair[1].artifact_ref));
    Ok(summaries)
}

/// Appends the summaries of the ledger entries not in `skipped`.
fn push_ledger_entries(
    registry_root: &Path,
    ledger_root: &Path,
    skipped: &std::collections::BTreeSet<String>,
    visibility: &VisibilityInput,
    summaries: &mut impl crate::bounded::VecSink<Summary>,
) -> Result<()> {
    for entry in crate::journal::list_artifacts(ledger_root)? {
        if skipped.contains(&entry.artifact_ref) {
            continue;
        }
        let value = crate::journal::read_artifact(ledger_root, &entry.artifact_ref)?;
        let summary = ledger_entry(registry_root, &entry.artifact_ref, value, visibility)?;
        crate::bounded::push(summaries, summary, MAX_CATALOG_ITEMS, "catalog summaries")?;
    }
    Ok(())
}

fn name_refs(artifact_ref: &str, pointers: Vec<crate::objects::ArtifactNamePointer>) -> Result<Vec<String>> {
    let mut name_refs = Vec::new();
    for pointer in pointers.into_iter().filter(|pointer| pointer.artifact_ref == artifact_ref) {
        crate::bounded::push(&mut name_refs, pointer.pointer_ref, MAX_CATALOG_REFS, "catalog name refs")?;
    }
    Ok(name_refs)
}

/// The summary of the registry artifact `artifact`.
pub(super) fn registry_entry(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    artifact: crate::objects::ArtifactRecord,
    visibility: &VisibilityInput,
) -> Result<Summary> {
    let payload_ref = match &artifact.payload {
        crate::objects::ArtifactPayloadRef::Inline { value_ref, .. } => value_ref.clone(),
        crate::objects::ArtifactPayloadRef::ContentRef { manifest_ref, .. } => manifest_ref.clone(),
    };
    let name_refs = name_refs(&artifact.artifact_ref, crate::objects::list_name_pointers(registry_root)?)?;
    let dependent_refs = super::reach::direct_dependents(registry_root, &artifact.artifact_ref)?;
    let classifications = registry_classifications(registry_root, ledger_root, &artifact)?;
    let value = molten_catalog_upgrades_core::inventory::summary_value(&SummaryValueInput {
        artifact_ref: &artifact.artifact_ref,
        artifact_kind: &artifact.kind,
        payload_ref: &payload_ref,
        name_refs: &name_refs,
        schema_refs: &artifact.schema_refs,
        dependency_refs: &artifact.dependency_refs,
        dependent_refs: &dependent_refs,
        effect_manifest_ref: artifact.effect_manifest_ref.as_deref(),
        policy_refs: &artifact.policy_refs,
        evidence_refs: &artifact.evidence_refs,
        classifications: &classifications,
        visibility_decision: "visible",
        redaction_profile_ref: visibility.redaction_profile_ref.as_deref(),
    })?;
    debug_assert!(!artifact.artifact_ref.is_empty());
    debug_assert!(!classifications.is_empty());
    Ok(Summary {
        artifact_ref: artifact.artifact_ref,
        artifact_kind: artifact.kind,
        payload_ref,
        name_refs,
        schema_refs: artifact.schema_refs,
        dependency_refs: artifact.dependency_refs,
        dependent_refs,
        effect_manifest_ref: artifact.effect_manifest_ref,
        policy_refs: artifact.policy_refs,
        evidence_refs: artifact.evidence_refs,
        classifications,
        visibility_decision: "visible".to_string(),
        value,
    })
}

fn registry_classifications(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    artifact: &crate::objects::ArtifactRecord,
) -> Result<Vec<String>> {
    let mut classifications = Vec::new();
    crate::bounded::push(&mut classifications, "registry-artifact".to_string(), MAX_CATALOG_REFS, CLASSIFICATIONS)?;
    let kind = format!("artifact-kind:{}", artifact.kind);
    crate::bounded::push(&mut classifications, kind, MAX_CATALOG_REFS, CLASSIFICATIONS)?;
    if let Ok(payload) = crate::objects::read_payload(registry_root, &artifact.artifact_ref) {
        for classification in super::probes::known_classifications(&payload) {
            crate::bounded::push(&mut classifications, classification, MAX_CATALOG_REFS, CLASSIFICATIONS)?;
        }
    }
    if let Some(ledger_root) = ledger_root
        && let Ok(value) = crate::journal::read_artifact(ledger_root, &artifact.artifact_ref)
    {
        let kind = format!("ledger-kind:{}", crate::journal::artifact_kind(&value));
        crate::bounded::push(&mut classifications, kind, MAX_CATALOG_REFS, CLASSIFICATIONS)?;
    }
    Ok(classifications)
}

/// The summary of the ledger-only entry `artifact_ref` holding `value`.
pub(super) fn ledger_entry(
    registry_root: &Path,
    artifact_ref: &str,
    value: IoValue,
    visibility: &VisibilityInput,
) -> Result<Summary> {
    let kind = crate::journal::artifact_kind(&value).to_string();
    let mut classifications = Vec::new();
    crate::bounded::push(&mut classifications, "ledger-artifact".to_string(), MAX_CATALOG_REFS, CLASSIFICATIONS)?;
    crate::bounded::push(&mut classifications, format!("ledger-kind:{kind}"), MAX_CATALOG_REFS, CLASSIFICATIONS)?;
    for classification in super::probes::known_classifications(&value) {
        crate::bounded::push(&mut classifications, classification, MAX_CATALOG_REFS, CLASSIFICATIONS)?;
    }
    let dependent_refs = crate::objects::impact_refs(registry_root, &[artifact_ref.to_string()]).unwrap_or_default();
    let pointers = crate::objects::list_name_pointers(registry_root).unwrap_or_default();
    let name_refs = name_refs(artifact_ref, pointers)?;
    let summary_value = molten_catalog_upgrades_core::inventory::summary_value(&SummaryValueInput {
        artifact_ref,
        artifact_kind: &kind,
        payload_ref: artifact_ref,
        name_refs: &name_refs,
        schema_refs: &[],
        dependency_refs: &[],
        dependent_refs: &dependent_refs,
        effect_manifest_ref: None,
        policy_refs: &[],
        evidence_refs: &[],
        classifications: &classifications,
        visibility_decision: "visible",
        redaction_profile_ref: visibility.redaction_profile_ref.as_deref(),
    })?;
    debug_assert!(!artifact_ref.is_empty());
    debug_assert!(classifications.len() >= 2);
    Ok(Summary {
        artifact_ref: artifact_ref.to_string(),
        artifact_kind: kind,
        payload_ref: artifact_ref.to_string(),
        name_refs,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        dependent_refs,
        effect_manifest_ref: None,
        policy_refs: Vec::new(),
        evidence_refs: Vec::new(),
        classifications,
        visibility_decision: "visible".to_string(),
        value: summary_value,
    })
}
