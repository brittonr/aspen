use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannelAdmissionInput {
    pub channel_pointer_ref: String,
    pub release_evidence_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannelAdmissionReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactClosure {
    pub roots: Vec<String>,
    pub closure_refs: Vec<String>,
    pub missing_refs: Vec<String>,
    pub closure_hash: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactImpact {
    pub seeds: Vec<String>,
    pub impacted_refs: Vec<String>,
    pub impact_hash: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactIndexRebuild {
    pub artifacts: usize,
    pub names: usize,
    pub receipt_value: IoValue,
}

pub fn install_artifact_with_chunk_store(
    root: &Path,
    input: &ArtifactInstallInput,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<ArtifactInstall> {
    let root = open_capability_artifact_root(root)?;
    install_artifact_with_root_and_chunk_store(&root, input, chunk_store)
}

pub fn install_artifact_with_root_and_chunk_store(
    root: &CapabilityArtifactRoot,
    input: &ArtifactInstallInput,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<ArtifactInstall> {
    validate_install_input(input)?;
    ensure_dirs(root)?;
    let payload = prepare_install_payload(root, &input.payload, chunk_store)?;
    let artifact = build_install_artifact(input, &payload.payload_ref)?;
    let identity_receipt = artifact_identity_receipt(&identity_input_from_artifact(&artifact))?;
    if identity_receipt.decision != "pass" {
        return Err(Failure::invalid_harness(format!(
            "artifact identity denied: {}",
            identity_receipt.diagnostics.join("; ")
        )));
    }
    let missing_dependencies = missing_dependencies(root, &input.dependency_refs)?;
    let decision = install_decision(&missing_dependencies);
    let refs = install_refs(input, &artifact, &identity_receipt.receipt_ref, payload.chunk_receipt_ref.as_ref())?;
    let diagnostics = install_diagnostics(&missing_dependencies)?;
    let receipt_value = install_receipt_value(&artifact, decision, &refs, &diagnostics, &missing_dependencies)?;
    commit_install(root, &artifact, &payload.payload_bytes, &receipt_value, missing_dependencies.is_empty())?;
    debug_assert_eq!(identity_receipt.decision, "pass");
    debug_assert_eq!(decision == "pass", missing_dependencies.is_empty());
    Ok(ArtifactInstall {
        artifact_ref: artifact.artifact_ref.clone(),
        decision: decision.to_string(),
        artifact,
        identity_receipt_ref: identity_receipt.receipt_ref,
        identity_receipt_value: identity_receipt.value,
        missing_dependencies,
        receipt_value,
    })
}
