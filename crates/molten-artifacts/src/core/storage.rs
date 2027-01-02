use super::super::*;

mod ledger;
pub(crate) use self::ledger::*;

/// The registry dependencies, readable members, recomputed closure, and closure digest must all
/// equal the snapshot's exact member set.
pub(in super::super) fn exact_member_closure(
    root: &CapabilityArtifactRoot,
    artifact: &ArtifactRecord,
    snapshot: &ReleaseSnapshot,
    expected_members: &[String],
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Result<bool> {
    let artifact_dependencies = sorted_unique(&artifact.dependency_refs);
    let mut is_exact_member_closure = artifact_dependencies == *expected_members;
    if !is_exact_member_closure {
        push_snapshot_diagnostic(
            diagnostics,
            "release snapshot registry dependencies do not match exact artifact members".to_string(),
        )?;
    }
    for member_ref in expected_members {
        if let Err(error) = read_artifact_with_root(root, member_ref) {
            is_exact_member_closure = false;
            push_snapshot_diagnostic(
                diagnostics,
                format!("tampered or missing snapshot member {member_ref}: {error}"),
            )?;
        }
    }
    let (closure_refs, missing_refs) = compute_closure_refs(root, expected_members)?;
    if !missing_refs.is_empty() {
        is_exact_member_closure = false;
        for missing_ref in &missing_refs {
            push_snapshot_diagnostic(diagnostics, format!("missing closure member {missing_ref}"))?;
        }
    }
    for missing_member in set_difference(&closure_refs, expected_members)? {
        is_exact_member_closure = false;
        push_snapshot_diagnostic(diagnostics, format!("snapshot omitted closure member {missing_member}"))?;
    }
    for unexpected_member in set_difference(expected_members, &closure_refs)? {
        is_exact_member_closure = false;
        push_snapshot_diagnostic(
            diagnostics,
            format!("snapshot listed unexpected closure member {unexpected_member}"),
        )?;
    }
    let closure_digest = canonical_hash(&closure_value(expected_members, &closure_refs, &missing_refs)?)?;
    if closure_digest != snapshot.dependency_closure_digest {
        is_exact_member_closure = false;
        push_snapshot_diagnostic(
            diagnostics,
            format!(
                "dependency closure digest mismatch: got {closure_digest}, expected {}",
                snapshot.dependency_closure_digest
            ),
        )?;
    }
    debug_assert!(!closure_digest.is_empty());
    debug_assert!(!is_exact_member_closure || missing_refs.is_empty());
    Ok(is_exact_member_closure)
}

pub(in super::super) fn push_snapshot_diagnostic(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    diagnostic: String,
) -> Result<()> {
    push_bounded(diagnostics, diagnostic, MAX_ARTIFACT_DIAGNOSTICS, "release snapshot diagnostics")
}

pub(in super::super) fn payload_value(payload: &ArtifactPayloadRef) -> Result<IoValue> {
    Ok(record("payload", vec![match payload {
        ArtifactPayloadRef::Inline {
            value_ref,
            length_bytes,
        } => {
            validate_ref(value_ref, molten_preserves_shell::FieldLabel("inline payload value ref"))?;
            record("inline", vec![string(value_ref), molten_preserves_shell::u64_value(*length_bytes)])
        }
        ArtifactPayloadRef::ContentRef {
            manifest_ref,
            length_bytes,
        } => {
            validate_ref(manifest_ref, molten_preserves_shell::FieldLabel("content payload manifest ref"))?;
            record("content-ref", vec![string(manifest_ref), molten_preserves_shell::u64_value(*length_bytes)])
        }
    }]))
}

pub(in super::super) fn parse_payload_ref(value: &RailValue) -> Result<ArtifactPayloadRef> {
    let value = value_to_iovalue(value);
    let fields = simple_record(&value, "payload", 1)?;
    let payload = value_to_iovalue(&fields[0]);
    if let Some(inline) = payload.collect_simple_record("inline", Some(2)) {
        return Ok(ArtifactPayloadRef::Inline {
            value_ref: required_ref(&inline[0], "inline payload ref")?,
            length_bytes: required_u64(&inline[1], "inline payload length")?,
        });
    }
    if let Some(content) = payload.collect_simple_record("content-ref", Some(2)) {
        return Ok(ArtifactPayloadRef::ContentRef {
            manifest_ref: required_ref(&content[0], "content payload manifest ref")?,
            length_bytes: required_u64(&content[1], "content payload length")?,
        });
    }
    Err(Failure::invalid_harness("artifact payload must be inline or content-ref"))
}

pub(in super::super) fn refs_value(refs: &[String]) -> IoValue {
    record("refs", vec![refs_sequence(refs)])
}

pub(in super::super) fn parse_refs_value(value: &IoValue, label: &str) -> Result<Vec<String>> {
    let fields = simple_record(value, "refs", 1)?;
    parse_ref_sequence_value(&fields[0], label)
}

pub(in super::super) fn refs_record(label: &'static str, refs: &[String]) -> IoValue {
    record(label, vec![refs_sequence(refs)])
}

pub(in super::super) fn sorted_unique(refs: &[String]) -> Vec<String> {
    refs.iter().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

pub(in super::super) fn chunk_root_with_root(
    root: &CapabilityArtifactRoot,
) -> Result<molten_local_materialization::local_store::ChunkStoreRoot> {
    molten_local_materialization::local_store::ChunkStoreRoot::open_artifact_chunks(root)
}

pub(in super::super) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    molten_preserves_shell::canonical_bytes(value)
}

pub(in super::super) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(in super::super) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    molten_preserves_shell::parse_canonical_bytes(bytes)
}

pub(in super::super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(in super::super) fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

pub(in super::super) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

pub(in super::super) fn bool_value(value: bool) -> IoValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}

pub(in super::super) fn value_to_iovalue(value: &RailValue) -> IoValue {
    molten_preserves_shell::value_to_iovalue(value)
}

pub(in super::super) fn put_payload_bytes(
    root: &CapabilityArtifactRoot,
    payload_bytes: &[u8],
    chunk_store: &impl ArtifactChunkStore,
) -> Result<ArtifactChunkPut> {
    let chunk_root = chunk_root_with_root(root)?;
    chunk_store.put_bytes_with_root(&chunk_root, "artifact-payload", payload_bytes, DEFAULT_ARTIFACT_CHUNK_SIZE)
}

pub(in super::super) fn read_chunk_object(
    root: &CapabilityArtifactRoot,
    manifest_ref: &str,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<ArtifactChunkRead> {
    let chunk_root = chunk_root_with_root(root)?;
    chunk_store.read_object_with_root(&chunk_root, manifest_ref)
}

pub(in super::super) fn name_key(key: NamePointerKey<'_>) -> Result<String> {
    canonical_hash(&record("artifact-name-key", vec![string(key.pointer_kind), string(key.name)]))
}

pub(in super::super) fn local_ref(kind: &'static str, refs: &[String]) -> Result<String> {
    canonical_hash(&record(kind, vec![refs_sequence(refs)]))
}

pub(in super::super) fn domain_for_kind(kind: &str) -> String {
    format!("molten.artifacts.domain.v1:{kind}")
}

pub(in super::super) fn scoped_name_view_key(key: ScopedNameKey<'_>) -> Result<String> {
    validate_dependency_label(key.scope, lbl("artifact name view scope"))?;
    validate_non_empty(key.name, lbl("artifact name view name"))?;
    Ok(format!("{}:{}", key.scope, key.name))
}

pub(in super::super) fn name_view_update_refs(
    input: &ArtifactNameViewInput,
    view: &ArtifactNameView,
    pointer: &ArtifactNamePointer,
) -> Result<Vec<String>> {
    let mut refs = vec![
        view.view_ref.clone(),
        pointer.pointer_ref.clone(),
        pointer.receipt_ref.clone(),
        input.target_ref.clone(),
    ];
    push_bounded(&mut refs, input.issuer_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    extend_cloned_bounded(&mut refs, &input.policy_refs, MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    extend_cloned_bounded(&mut refs, &input.evidence_refs, MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    extend_cloned_bounded(&mut refs, &input.capability_refs, MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    if let Some(previous_view_ref) = view.previous_view_ref.as_ref() {
        push_bounded(&mut refs, previous_view_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    }
    if let Some(tombstone_ref) = input.tombstone_ref.as_ref() {
        push_bounded(&mut refs, tombstone_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    }
    Ok(sorted_unique(&refs))
}
