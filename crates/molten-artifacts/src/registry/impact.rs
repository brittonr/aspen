use super::super::*;

pub fn affected_refs_with_root(root: &CapabilityArtifactRoot, seeds: &[String]) -> Result<Vec<String>> {
    validate_refs(seeds, "artifact impact seed ref")?;
    let db = ensure_index_tables(root)?;
    let mut impacted: std::collections::BTreeSet<String> = seeds.iter().cloned().collect();
    let mut frontier: Vec<String> = seeds.to_vec();
    while let Some(current) = frontier.pop() {
        let dependents = {
            let read_txn = db.begin_read().map_err(index_error)?;
            let reverse = read_txn.open_table(INDEX_REVERSE).map_err(index_error)?;
            if let Some(bytes) = reverse.get(current.as_str()).map_err(index_error)? {
                parse_refs_value(&parse_canonical_bytes(bytes.value())?, "reverse")?
            } else {
                Vec::new()
            }
        };
        for dependent in dependents {
            if impacted.insert(dependent.clone()) {
                push_bounded(&mut frontier, dependent, MAX_ARTIFACT_RECORDS, "artifact impact frontier")?;
            }
        }
    }
    debug_assert!(frontier.is_empty());
    debug_assert!(impacted.len() >= seeds.iter().collect::<std::collections::BTreeSet<_>>().len());
    Ok(impacted.into_iter().collect())
}

// r[impl molten.release_snapshots.namespace_snapshot_artifacts]
pub fn release_snapshot_value_input(
    root: &Path,
    draft: &ReleaseSnapshotDraftInput,
) -> Result<ReleaseSnapshotValueInput> {
    let root = open_capability_artifact_root(root)?;
    release_snapshot_value_input_with_root(&root, draft)
}

pub fn release_snapshot_value_input_with_root(
    root: &CapabilityArtifactRoot,
    draft: &ReleaseSnapshotDraftInput,
) -> Result<ReleaseSnapshotValueInput> {
    validate_release_snapshot_draft(draft)?;
    let artifact_refs = sorted_unique(&draft.artifact_refs);
    let closure_refs = require_exact_closure_refs(root, &artifact_refs)?;
    let no_missing_refs = Vec::new();
    let dependency_closure_digest = canonical_hash(&closure_value(&artifact_refs, &closure_refs, &no_missing_refs)?)?;
    let dependency_index_ref = release_snapshot_dependency_index_digest(root, &artifact_refs)?;
    let subject = ReleaseSnapshotSubjectInput {
        namespace_scope: &draft.namespace_scope,
        snapshot_id: &draft.snapshot_id,
        artifact_refs: &artifact_refs,
        artifact_set_ref: draft.artifact_set_ref.as_deref(),
        dependency_closure_digest: &dependency_closure_digest,
        dependency_index_ref: &dependency_index_ref,
        doc_refs: &draft.doc_refs,
        transcript_refs: &draft.transcript_refs,
        expected_receipt_refs: &draft.expected_receipt_refs,
        policy_refs: &draft.policy_refs,
        provenance_refs: &draft.provenance_refs,
        source_gate_refs: &draft.source_gate_refs,
        resource_refs: &draft.resource_refs,
        compatibility_refs: &draft.compatibility_refs,
        migration_refs: &draft.migration_refs,
        upgrade_session_refs: &draft.upgrade_session_refs,
        rollback_refs: &draft.rollback_refs,
        cutover_refs: &draft.cutover_refs,
        caveats: &draft.caveats,
        non_claims: &draft.non_claims,
        redaction_profile_ref: draft.redaction_profile_ref.as_deref(),
        stale_evidence_refs: &draft.stale_evidence_refs,
    };
    let signature_subject_ref = release_snapshot_subject_ref(&subject)?;
    debug_assert!(!signature_subject_ref.is_empty());
    debug_assert!(!dependency_closure_digest.is_empty());
    Ok(ReleaseSnapshotValueInput {
        namespace_scope: draft.namespace_scope.clone(),
        snapshot_id: draft.snapshot_id.clone(),
        artifact_refs,
        artifact_set_ref: draft.artifact_set_ref.clone(),
        dependency_closure_digest,
        dependency_index_ref,
        doc_refs: sorted_unique(&draft.doc_refs),
        transcript_refs: sorted_unique(&draft.transcript_refs),
        expected_receipt_refs: sorted_unique(&draft.expected_receipt_refs),
        policy_refs: sorted_unique(&draft.policy_refs),
        provenance_refs: sorted_unique(&draft.provenance_refs),
        source_gate_refs: sorted_unique(&draft.source_gate_refs),
        resource_refs: sorted_unique(&draft.resource_refs),
        compatibility_refs: sorted_unique(&draft.compatibility_refs),
        migration_refs: sorted_unique(&draft.migration_refs),
        upgrade_session_refs: sorted_unique(&draft.upgrade_session_refs),
        rollback_refs: sorted_unique(&draft.rollback_refs),
        cutover_refs: sorted_unique(&draft.cutover_refs),
        caveats: sorted_unique(&draft.caveats),
        non_claims: sorted_unique(&draft.non_claims),
        redaction_profile_ref: draft.redaction_profile_ref.clone(),
        signature_subject_ref,
        signature_refs: sorted_unique(&draft.signature_refs),
        stale_evidence_refs: sorted_unique(&draft.stale_evidence_refs),
    })
}
