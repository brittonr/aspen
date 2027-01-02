use super::*;

pub fn read_artifact(root: &Path, artifact_ref: &str) -> Result<ArtifactRecord> {
    let root = open_capability_artifact_root(root)?;
    read_artifact_with_root(&root, artifact_ref)
}

pub fn read_artifact_with_root(root: &CapabilityArtifactRoot, artifact_ref: &str) -> Result<ArtifactRecord> {
    validate_ref(artifact_ref, molten_preserves_shell::FieldLabel("artifact ref"))?;
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let table = read_txn.open_table(INDEX_ARTIFACTS).map_err(index_error)?;
    let Some(bytes) = table.get(artifact_ref).map_err(index_error)? else {
        return Err(Failure::invalid_harness(format!("artifact {artifact_ref} not found")));
    };
    let value = parse_canonical_bytes(bytes.value())?;
    let artifact = parse_artifact_value(&value)?;
    if artifact.artifact_ref != artifact_ref {
        return Err(Failure::invalid_harness(format!(
            "artifact registry content hash mismatch: got {}, expected {artifact_ref}",
            artifact.artifact_ref
        )));
    }
    Ok(artifact)
}

pub fn read_payload_with_chunk_store(
    root: &Path,
    artifact_ref: &str,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<IoValue> {
    let root = open_capability_artifact_root(root)?;
    read_payload_with_root_and_chunk_store(&root, artifact_ref, chunk_store)
}

pub fn read_payload_with_root_and_chunk_store(
    root: &CapabilityArtifactRoot,
    artifact_ref: &str,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<IoValue> {
    let artifact = read_artifact_with_root(root, artifact_ref)?;
    debug_assert_eq!(artifact.artifact_ref, artifact_ref);
    match &artifact.payload {
        ArtifactPayloadRef::Inline { value_ref, .. } => {
            let db = ensure_index_tables(root)?;
            let read_txn = db.begin_read().map_err(index_error)?;
            let table = read_txn.open_table(INDEX_PAYLOADS).map_err(index_error)?;
            let Some(bytes) = table.get(artifact_ref).map_err(index_error)? else {
                return Err(Failure::invalid_harness(format!("inline payload for artifact {artifact_ref} not found")));
            };
            let value = parse_canonical_bytes(bytes.value())?;
            let actual_ref = canonical_hash(&value)?;
            if &actual_ref != value_ref {
                return Err(Failure::invalid_harness(format!(
                    "artifact payload hash mismatch: got {actual_ref}, expected {value_ref}"
                )));
            }
            debug_assert_eq!(&actual_ref, value_ref);
            Ok(value)
        }
        ArtifactPayloadRef::ContentRef { manifest_ref, .. } => {
            let read = read_chunk_object(root, manifest_ref, chunk_store)?;
            let value = parse_canonical_bytes(&read.bytes)?;
            Ok(value)
        }
    }
}

pub fn list_entries(root: &Path, kind_filter: Option<&str>) -> Result<Vec<ArtifactRecord>> {
    let root = open_capability_artifact_root(root)?;
    list_entries_with_root(&root, kind_filter)
}

pub fn list_entries_with_root(root: &CapabilityArtifactRoot, kind_filter: Option<&str>) -> Result<Vec<ArtifactRecord>> {
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let table = read_txn.open_table(INDEX_ARTIFACTS).map_err(index_error)?;
    let mut artifacts = Vec::new();
    for item in table.iter().map_err(index_error)? {
        let (_key, bytes) = item.map_err(index_error)?;
        let value = parse_canonical_bytes(bytes.value())?;
        let artifact = parse_artifact_value(&value)?;
        if kind_filter.is_none_or(|kind| kind == artifact.kind) {
            push_bounded(&mut artifacts, artifact, MAX_ARTIFACT_RECORDS, "artifact registry list artifacts")?;
        }
    }
    artifacts.sort_by(|left, right| left.artifact_ref.cmp(&right.artifact_ref));
    Ok(artifacts)
}

pub fn set_name_pointer(root: &Path, input: &SetNamePointerInput<'_>) -> Result<ArtifactNamePointer> {
    let root = open_capability_artifact_root(root)?;
    set_name_pointer_with_root(&root, input)
}

pub fn set_name_pointer_with_root(
    root: &CapabilityArtifactRoot,
    input: &SetNamePointerInput<'_>,
) -> Result<ArtifactNamePointer> {
    validate_pointer_kind(input.pointer_kind)?;
    validate_non_empty(input.name, molten_preserves_shell::FieldLabel("artifact pointer name"))?;
    validate_ref(input.artifact_ref, molten_preserves_shell::FieldLabel("artifact pointer ref"))?;
    validate_refs(input.policy_refs, "artifact pointer policy ref")?;
    validate_refs(input.evidence_refs, "artifact pointer evidence ref")?;
    read_artifact_with_root(root, input.artifact_ref)?;
    let pointer_key = NamePointerKey {
        pointer_kind: input.pointer_kind,
        name: input.name,
    };
    let previous = read_name_pointer_with_root(root, pointer_key)?.map(|pointer| pointer.artifact_ref);
    let mut refs = Vec::new();
    push_bounded(&mut refs, input.artifact_ref.to_string(), MAX_ARTIFACT_REF_LIST, "artifact name pointer refs")?;
    extend_cloned_bounded(&mut refs, input.policy_refs, MAX_ARTIFACT_REF_LIST, "artifact name pointer refs")?;
    extend_cloned_bounded(&mut refs, input.evidence_refs, MAX_ARTIFACT_REF_LIST, "artifact name pointer refs")?;
    if let Some(previous) = previous.as_ref() {
        push_bounded(&mut refs, previous.clone(), MAX_ARTIFACT_REF_LIST, "artifact name pointer refs")?;
    }
    let receipt_value = artifact_receipt_value(&ArtifactReceiptValueInput {
        operation: "name-set",
        decision: "pass",
        subject_ref: input.artifact_ref,
        name: Some(input.name),
        refs: &refs,
        diagnostics: &[],
        checks: &[("names-are-metadata", "pass"), ("artifact-content-immutable", "pass")],
    })?;
    let receipt = parse_artifact_receipt(&receipt_value)?;
    let pointer = name_pointer_value(&NamePointerValueInput {
        pointer_kind: input.pointer_kind,
        name: input.name,
        artifact_ref: input.artifact_ref,
        previous_ref: previous.as_deref(),
        policy_refs: input.policy_refs,
        receipt_ref: &receipt.receipt_ref,
    })?;
    let parsed = parse_name_pointer_value(&pointer)?;
    let db = ensure_index_tables(root)?;
    let write_txn = db.begin_write().map_err(index_error)?;
    {
        let mut names = write_txn.open_table(INDEX_NAMES).map_err(index_error)?;
        names
            .insert(name_key(pointer_key)?.as_str(), canonical_bytes(&pointer)?.as_slice())
            .map_err(index_error)?;
    }
    store_receipt_in_tx(&write_txn, &receipt_value)?;
    write_txn.commit().map_err(index_error)?;
    debug_assert_eq!(parsed.artifact_ref, input.artifact_ref);
    debug_assert_eq!(parsed.name, input.name);
    Ok(parsed)
}

// r[impl molten.artifacts.name_view_records]
pub fn name_view_value(input: &ArtifactNameViewInput, previous_view_ref: Option<&str>) -> Result<IoValue> {
    validate_name_view_input(input)?;
    if let Some(previous_view_ref) = previous_view_ref {
        validate_ref(previous_view_ref, molten_preserves_shell::FieldLabel("artifact name view previous ref"))?;
    }
    debug_assert!(!input.name.is_empty());
    debug_assert!(!input.target_ref.is_empty());
    Ok(record("artifact-name-view-v1", vec![
        string(molten_preserves_shell::ARTIFACT_NAME_VIEW_SCHEMA),
        record("kind", vec![string(&input.view_kind)]),
        record("name", vec![string(&input.name)]),
        record("scope", vec![string(&input.scope)]),
        record("target", vec![string(&input.target_kind), string(&input.target_ref)]),
        record("issuer", vec![string(&input.issuer_ref)]),
        record("previous", vec![optional_ref_value(previous_view_ref)]),
        record("tombstone", vec![optional_ref_value(input.tombstone_ref.as_deref())]),
        record("policy", vec![refs_sequence(&sorted_unique(&input.policy_refs))]),
        record("evidence", vec![refs_sequence(&sorted_unique(&input.evidence_refs))]),
        checks_value(&[
            "names-are-metadata",
            "target-is-exact-ref",
            "name-view-is-not-authority",
            "updates-do-not-change-artifact-identity",
        ]),
    ]))
}
