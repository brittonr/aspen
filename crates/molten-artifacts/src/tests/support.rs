use super::*;

pub(super) struct TestTempDir(tempfile::TempDir);

impl std::ops::Deref for TestTempDir {
    type Target = std::path::Path;

    fn deref(&self) -> &Self::Target {
        self.0.path()
    }
}

impl AsRef<std::path::Path> for TestTempDir {
    fn as_ref(&self) -> &std::path::Path {
        self.0.path()
    }
}

pub(super) fn temp_dir(name: &str) -> TestTempDir {
    TestTempDir(
        tempfile::Builder::new()
            .prefix(&format!("molten-{name}-"))
            .tempdir()
            .expect("create artifact test temp dir"),
    )
}

#[derive(Default)]
pub(super) struct InMemoryArtifactChunkStore {
    objects: std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>>,
}

impl ArtifactChunkStore for InMemoryArtifactChunkStore {
    fn put_bytes_with_root(
        &self,
        _chunk_root: &molten_local_materialization::local_store::ChunkStoreRoot,
        object_kind: &str,
        bytes: &[u8],
        _chunk_bytes: u64,
    ) -> Result<ArtifactChunkPut> {
        let manifest_value =
            record("in-memory-artifact-chunk-manifest", vec![string(object_kind), IoValue::bytes(bytes.to_vec())]);
        let manifest_ref = canonical_hash(&manifest_value)?;
        self.objects.borrow_mut().insert(manifest_ref.clone(), bytes.to_vec());
        let receipt_value = record("in-memory-artifact-chunk-receipt", vec![string(&manifest_ref)]);
        Ok(ArtifactChunkPut {
            manifest_ref,
            receipt_value,
        })
    }

    fn read_object_with_root(
        &self,
        _chunk_root: &molten_local_materialization::local_store::ChunkStoreRoot,
        manifest_ref: &str,
    ) -> Result<ArtifactChunkRead> {
        let objects = self.objects.borrow();
        let Some(bytes) = objects.get(manifest_ref) else {
            return Err(Failure::invalid_harness(format!("in-memory artifact chunk object {manifest_ref} not found")));
        };
        Ok(ArtifactChunkRead { bytes: bytes.clone() })
    }
}

pub(super) fn install_artifact(root: &Path, input: &ArtifactInstallInput) -> Result<ArtifactInstall> {
    install_artifact_with_chunk_store(root, input, &InMemoryArtifactChunkStore::default())
}

pub(super) fn install_artifact_with_root(
    root: &CapabilityArtifactRoot,
    input: &ArtifactInstallInput,
) -> Result<ArtifactInstall> {
    install_artifact_with_root_and_chunk_store(root, input, &InMemoryArtifactChunkStore::default())
}

pub(super) fn read_payload(root: &Path, artifact_ref: &str) -> Result<IoValue> {
    read_payload_with_chunk_store(root, artifact_ref, &InMemoryArtifactChunkStore::default())
}

pub(super) fn read_payload_with_root(root: &CapabilityArtifactRoot, artifact_ref: &str) -> Result<IoValue> {
    read_payload_with_root_and_chunk_store(root, artifact_ref, &InMemoryArtifactChunkStore::default())
}

pub(super) fn install_release_snapshot(
    root: &Path,
    input: &ReleaseSnapshotInstallInput,
) -> Result<ReleaseSnapshotInstall> {
    install_release_snapshot_with_chunk_store(root, input, &InMemoryArtifactChunkStore::default())
}

pub(super) fn verify_release_snapshot(
    root: &Path,
    input: &ReleaseSnapshotVerifyInput,
) -> Result<ReleaseSnapshotVerifyReceipt> {
    verify_release_snapshot_with_chunk_store(root, input, &InMemoryArtifactChunkStore::default())
}

pub(super) fn set_release_channel(root: &Path, input: &ReleaseChannelUpdateInput) -> Result<ReleaseChannelUpdate> {
    set_release_channel_with_chunk_store(root, input, &InMemoryArtifactChunkStore::default())
}

pub(super) struct ChannelAdmissionRefs {
    pub(super) channel_pointer_ref: String,
    pub(super) verified_receipt_ref: String,
}

pub(super) struct ExactNameUseRefs {
    pub(super) exact_artifact_ref: String,
    pub(super) resolution_ref: String,
}

/// Name-only use is denied; use bound to the exact ref, its resolution receipt, and policy evidence
/// passes.
pub(super) fn assert_name_use_requires_exact_ref(refs: ExactNameUseRefs) {
    let name_only = name_view_use_receipt(&ArtifactNameUseInput {
        operation: "remote-execution-admission".to_string(),
        name: Some("trusted/release".to_string()),
        exact_artifact_ref: None,
        resolution_receipt_ref: None,
        policy_refs: Vec::new(),
        provenance_refs: Vec::new(),
        capability_refs: Vec::new(),
    })
    .expect("name-only use receipt");
    assert_eq!(name_only.decision, "deny");
    assert!(name_only.diagnostics.iter().any(|diagnostic| diagnostic.contains("name-only use denies")));
    let admitted = name_view_use_receipt(&ArtifactNameUseInput {
        operation: "remote-execution-admission".to_string(),
        name: Some("policy/main".to_string()),
        exact_artifact_ref: Some(refs.exact_artifact_ref),
        resolution_receipt_ref: Some(refs.resolution_ref),
        policy_refs: vec![test_ref("name-use-policy")],
        provenance_refs: vec![test_ref("name-use-provenance")],
        capability_refs: vec![test_ref("name-use-capability")],
    })
    .expect("admitted exact-ref use receipt");
    assert_eq!(admitted.decision, "pass");
}

pub(super) struct InstallFixture<'a> {
    pub(super) kind: &'a str,
    pub(super) label: &'a str,
    pub(super) dependency_refs: &'a [String],
}

pub(super) struct NameViewFixture<'a> {
    pub(super) view_kind: &'a str,
    pub(super) name: &'a str,
    pub(super) scope: &'a str,
    pub(super) target_ref: &'a str,
}

pub(super) struct ReleaseDraftSpec<'a> {
    pub(super) namespace_scope: &'a str,
    pub(super) snapshot_id: &'a str,
    pub(super) artifact_refs: &'a [String],
}

pub(super) struct IdentityFixture<'a> {
    pub(super) kind: &'a str,
    pub(super) identity_domain: &'a str,
    pub(super) payload_ref: &'a str,
    pub(super) schema_refs: &'a [String],
    pub(super) dependency_summary_refs: &'a [String],
    pub(super) policy_refs: &'a [String],
    pub(super) provenance_refs: &'a [String],
}

pub(super) fn test_input(spec: InstallFixture<'_>) -> ArtifactInstallInput {
    ArtifactInstallInput {
        kind: spec.kind.to_string(),
        payload: record("payload", vec![string(spec.label)]),
        schema_refs: vec![test_ref(&format!("schema-{}", spec.label))],
        dependency_refs: spec.dependency_refs.to_vec(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref(&format!("policy-{}", spec.label))],
        evidence_refs: vec![test_ref(&format!("evidence-{}", spec.label))],
        installer_ref: test_ref(&format!("installer-{}", spec.label)),
        capability_refs: vec![test_ref(&format!("capability-{}", spec.label))],
    }
}

pub(super) fn name_view_input(spec: NameViewFixture<'_>) -> ArtifactNameViewInput {
    ArtifactNameViewInput {
        view_kind: spec.view_kind.to_string(),
        name: spec.name.to_string(),
        scope: spec.scope.to_string(),
        target_kind: "artifact-ref".to_string(),
        target_ref: spec.target_ref.to_string(),
        issuer_ref: test_ref(&format!("issuer-{}-{}", spec.scope, spec.name)),
        policy_refs: vec![test_ref(&format!("policy-{}-{}", spec.scope, spec.name))],
        evidence_refs: vec![test_ref(&format!("evidence-{}-{}", spec.scope, spec.name))],
        capability_refs: vec![test_ref(&format!("capability-{}-{}", spec.scope, spec.name))],
        tombstone_ref: None,
    }
}

pub(super) fn release_snapshot_draft(spec: ReleaseDraftSpec<'_>) -> ReleaseSnapshotDraftInput {
    let snapshot_id = spec.snapshot_id;
    assert!(!spec.namespace_scope.is_empty());
    assert!(!snapshot_id.is_empty());
    ReleaseSnapshotDraftInput {
        namespace_scope: spec.namespace_scope.to_string(),
        snapshot_id: snapshot_id.to_string(),
        artifact_refs: spec.artifact_refs.to_vec(),
        artifact_set_ref: Some(test_ref(&format!("artifact-set-{snapshot_id}"))),
        doc_refs: vec![test_ref(&format!("doc-{snapshot_id}"))],
        transcript_refs: vec![test_ref(&format!("transcript-{snapshot_id}"))],
        expected_receipt_refs: vec![test_ref(&format!("receipt-{snapshot_id}"))],
        policy_refs: vec![test_ref(&format!("policy-{snapshot_id}"))],
        provenance_refs: vec![test_ref(&format!("provenance-{snapshot_id}"))],
        source_gate_refs: vec![test_ref(&format!("source-gate-{snapshot_id}"))],
        resource_refs: vec![test_ref(&format!("resource-{snapshot_id}"))],
        compatibility_refs: vec![test_ref(&format!("compatibility-{snapshot_id}"))],
        migration_refs: vec![test_ref(&format!("migration-{snapshot_id}"))],
        upgrade_session_refs: vec![test_ref(&format!("upgrade-{snapshot_id}"))],
        rollback_refs: vec![test_ref(&format!("rollback-{snapshot_id}"))],
        cutover_refs: vec![test_ref(&format!("cutover-{snapshot_id}"))],
        caveats: vec!["pilot-scope".to_string(), "redaction: internal-only".to_string()],
        non_claims: vec!["channel names do not grant authority, deployment, or execution".to_string()],
        redaction_profile_ref: Some(test_ref(&format!("redaction-{snapshot_id}"))),
        signature_refs: vec![test_ref(&format!("signature-{snapshot_id}"))],
        stale_evidence_refs: Vec::new(),
    }
}

pub(super) fn identity_input(spec: IdentityFixture<'_>) -> ArtifactIdentityInput<'_> {
    ArtifactIdentityInput {
        kind: spec.kind,
        identity_domain: spec.identity_domain,
        canonical_payload_ref: spec.payload_ref,
        canonicalizer: PRESERVES_VALUE_CANONICALIZER,
        artifact_ref: None,
        schema_refs: spec.schema_refs,
        dependency_summary_refs: spec.dependency_summary_refs,
        effect_manifest_ref: None,
        policy_refs: spec.policy_refs,
        provenance_refs: spec.provenance_refs,
        hash_algorithm: ARTIFACT_IDENTITY_HASH_ALGORITHM,
    }
}

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("artifact-test-ref", vec![string(label)])).expect("test ref")
}
