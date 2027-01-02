use super::*;

pub fn direct_dependencies(root: &Path, artifact_ref: &str) -> Result<Vec<String>> {
    let root = open_capability_artifact_root(root)?;
    direct_dependencies_with_root(&root, artifact_ref)
}

pub fn direct_dependencies_with_root(root: &CapabilityArtifactRoot, artifact_ref: &str) -> Result<Vec<String>> {
    Ok(read_artifact_with_root(root, artifact_ref)?.dependency_refs)
}

pub fn dependency_closure(root: &Path, roots: &[String]) -> Result<ArtifactClosure> {
    let root = open_capability_artifact_root(root)?;
    dependency_closure_with_root(&root, roots)
}

pub fn dependency_closure_with_root(root: &CapabilityArtifactRoot, roots: &[String]) -> Result<ArtifactClosure> {
    let (closure_refs, missing_refs) = compute_closure_refs(root, roots)?;
    let closure_value = closure_value(roots, &closure_refs, &missing_refs)?;
    let closure_hash = canonical_hash(&closure_value)?;
    let decision = if missing_refs.is_empty() { "pass" } else { "deny" };
    let mut diagnostics = Vec::new();
    for missing in &missing_refs {
        push_bounded(
            &mut diagnostics,
            format!("missing dependency {missing}"),
            MAX_ARTIFACT_DIAGNOSTICS,
            "artifact dependency closure diagnostics",
        )?;
    }
    let mut refs = Vec::new();
    extend_cloned_bounded(&mut refs, roots, MAX_ARTIFACT_REF_LIST, "artifact dependency closure refs")?;
    extend_cloned_bounded(&mut refs, &closure_refs, MAX_ARTIFACT_REF_LIST, "artifact dependency closure refs")?;
    extend_cloned_bounded(&mut refs, &missing_refs, MAX_ARTIFACT_REF_LIST, "artifact dependency closure refs")?;
    push_bounded(&mut refs, closure_hash.clone(), MAX_ARTIFACT_REF_LIST, "artifact dependency closure refs")?;
    let receipt_value = artifact_receipt_value(&ArtifactReceiptValueInput {
        operation: "dependency-closure",
        decision,
        subject_ref: &closure_hash,
        name: None,
        refs: &refs,
        diagnostics: &diagnostics,
        checks: &[
            ("dependency-closure", if missing_refs.is_empty() { "pass" } else { "fail" }),
            ("closure-hash", "pass"),
            ("ordered-refs", "pass"),
        ],
    })?;
    store_receipt(root, &receipt_value)?;
    debug_assert!(!closure_hash.is_empty());
    debug_assert_eq!(decision == "pass", missing_refs.is_empty());
    Ok(ArtifactClosure {
        roots: sorted_unique(roots),
        closure_refs,
        missing_refs,
        closure_hash,
        receipt_value,
    })
}

pub fn impact(root: &Path, seeds: &[String]) -> Result<ArtifactImpact> {
    let root = open_capability_artifact_root(root)?;
    impact_with_root(&root, seeds)
}

pub fn impact_with_root(root: &CapabilityArtifactRoot, seeds: &[String]) -> Result<ArtifactImpact> {
    let impacted_refs = affected_refs_with_root(root, seeds)?;
    let impact_value = record("artifact-impact-v1", vec![
        refs_record("seeds", &sorted_unique(seeds)),
        refs_record("impacted", &impacted_refs),
    ]);
    let impact_hash = canonical_hash(&impact_value)?;
    let mut refs = sorted_unique(seeds);
    extend_cloned_bounded(&mut refs, &impacted_refs, MAX_ARTIFACT_REF_LIST, "artifact impact refs")?;
    push_bounded(&mut refs, impact_hash.clone(), MAX_ARTIFACT_REF_LIST, "artifact impact refs")?;
    let receipt_value = artifact_receipt_value(&ArtifactReceiptValueInput {
        operation: "impact",
        decision: "pass",
        subject_ref: &impact_hash,
        name: None,
        refs: &refs,
        diagnostics: &[],
        checks: &[("reverse-dependency-impact", "pass"), ("impact-hash", "pass")],
    })?;
    store_receipt(root, &receipt_value)?;
    debug_assert!(!impact_hash.is_empty());
    debug_assert!(refs.len() >= impacted_refs.len());
    Ok(ArtifactImpact {
        seeds: sorted_unique(seeds),
        impacted_refs,
        impact_hash,
        receipt_value,
    })
}

pub fn impact_refs(root: &Path, seeds: &[String]) -> Result<Vec<String>> {
    let root = open_capability_artifact_root(root)?;
    affected_refs_with_root(&root, seeds)
}
