use crate::*;

// r[impl molten.release_snapshots.channel_view_non_authority]
pub fn set_release_channel_with_chunk_store(
    root: &Path,
    input: &ReleaseChannelUpdateInput,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<ReleaseChannelUpdate> {
    let root = open_capability_artifact_root(root)?;
    set_release_channel_with_root_and_chunk_store(&root, input, chunk_store)
}

pub fn set_release_channel_with_root_and_chunk_store(
    root: &CapabilityArtifactRoot,
    input: &ReleaseChannelUpdateInput,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<ReleaseChannelUpdate> {
    validate_release_channel_update_input(input)?;
    let artifact = read_artifact_with_root(root, &input.snapshot_ref)?;
    if artifact.kind != RELEASE_SNAPSHOT_ARTIFACT_KIND {
        return Err(Failure::invalid_harness(format!(
            "release channel target {} is {}, expected {RELEASE_SNAPSHOT_ARTIFACT_KIND}",
            input.snapshot_ref, artifact.kind
        )));
    }
    parse_release_snapshot_value(&read_payload_with_root_and_chunk_store(root, &input.snapshot_ref, chunk_store)?)?;
    let pointer = set_name_pointer_with_root(root, &SetNamePointerInput {
        pointer_kind: "channel",
        name: &input.channel,
        artifact_ref: &input.snapshot_ref,
        policy_refs: &input.policy_refs,
        evidence_refs: &input.evidence_refs,
    })?;
    let refs = release_channel_update_refs(input, &pointer)?;
    let diagnostics = vec!["release channels are mutable non-authority views over immutable snapshot refs".to_string()];
    let receipt_value = artifact_receipt_value(&ArtifactReceiptValueInput {
        operation: "release-channel-update",
        decision: "pass",
        subject_ref: &pointer.pointer_ref,
        name: Some(&input.channel),
        refs: &refs,
        diagnostics: &diagnostics,
        checks: &[
            ("channel-is-mutable-view", "pass"),
            ("snapshot-immutable-artifact", "pass"),
            ("channel-is-not-authority", "pass"),
            ("capability-check", "pass"),
            ("policy-check", "pass"),
        ],
    })?;
    store_receipt(root, &receipt_value)?;
    debug_assert_eq!(artifact.kind, RELEASE_SNAPSHOT_ARTIFACT_KIND);
    debug_assert_eq!(pointer.artifact_ref, input.snapshot_ref);
    Ok(ReleaseChannelUpdate {
        pointer,
        receipt_ref: canonical_hash(&receipt_value)?,
        receipt_value,
    })
}

pub fn release_channel_admission_receipt(
    input: &ReleaseChannelAdmissionInput,
) -> Result<ReleaseChannelAdmissionReceipt> {
    validate_release_channel_admission_input(input)?;
    let diagnostics = release_channel_admission_diagnostics(input)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let refs = release_channel_admission_refs(input)?;
    let receipt_value = artifact_receipt_value(&ArtifactReceiptValueInput {
        operation: "release-channel-admission",
        decision,
        subject_ref: &input.channel_pointer_ref,
        name: None,
        refs: &refs,
        diagnostics: &diagnostics,
        checks: &[
            ("channel-is-not-authority", "pass"),
            ("release-evidence-bound", pass_fail(!input.release_evidence_refs.is_empty())),
            ("policy-bound", pass_fail(!input.policy_refs.is_empty())),
            ("provenance-bound", pass_fail(!input.provenance_refs.is_empty())),
            ("source-gate-bound", pass_fail(!input.source_gate_refs.is_empty())),
            ("authority-bound", pass_fail(!input.authority_refs.is_empty())),
            ("resource-bound", pass_fail(!input.resource_refs.is_empty())),
        ],
    })?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!refs.is_empty());
    Ok(ReleaseChannelAdmissionReceipt {
        receipt_ref: canonical_hash(&receipt_value)?,
        decision: decision.to_string(),
        diagnostics,
        value: receipt_value,
    })
}
