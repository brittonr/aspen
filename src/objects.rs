pub use molten_artifacts::*;

pub(crate) struct BlocksArtifactChunkStore;

impl molten_artifacts::ArtifactChunkStore for BlocksArtifactChunkStore {
    fn put_bytes_with_root(
        &self,
        chunk_root: &crate::local_store::ChunkStoreRoot,
        object_kind: &str,
        bytes: &[u8],
        chunk_size_bytes: u64,
    ) -> crate::failures::Result<molten_artifacts::ArtifactChunkPut> {
        let put = crate::blocks::put_bytes_with_root(chunk_root, object_kind, bytes, chunk_size_bytes)?;
        Ok(molten_artifacts::ArtifactChunkPut {
            manifest_ref: put.manifest_ref,
            receipt_value: put.receipt_value,
        })
    }

    fn read_object_with_root(
        &self,
        chunk_root: &crate::local_store::ChunkStoreRoot,
        manifest_ref: &str,
    ) -> crate::failures::Result<molten_artifacts::ArtifactChunkRead> {
        let read = crate::blocks::read_object_with_root(chunk_root, manifest_ref)?;
        Ok(molten_artifacts::ArtifactChunkRead { bytes: read.bytes })
    }
}

pub fn install_artifact(
    root: &std::path::Path,
    input: &molten_artifacts::ArtifactInstallInput,
) -> crate::failures::Result<molten_artifacts::ArtifactInstall> {
    molten_artifacts::install_artifact_with_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn install_artifact_with_root(
    root: &molten_artifacts::CapabilityArtifactRoot,
    input: &molten_artifacts::ArtifactInstallInput,
) -> crate::failures::Result<molten_artifacts::ArtifactInstall> {
    molten_artifacts::install_artifact_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn read_payload(root: &std::path::Path, artifact_ref: &str) -> crate::failures::Result<preserves::IOValue> {
    molten_artifacts::read_payload_with_chunk_store(root, artifact_ref, &BlocksArtifactChunkStore)
}

pub fn read_payload_with_root(
    root: &molten_artifacts::CapabilityArtifactRoot,
    artifact_ref: &str,
) -> crate::failures::Result<preserves::IOValue> {
    molten_artifacts::read_payload_with_root_and_chunk_store(root, artifact_ref, &BlocksArtifactChunkStore)
}

pub fn install_release_snapshot(
    root: &std::path::Path,
    input: &molten_artifacts::ReleaseSnapshotInstallInput,
) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotInstall> {
    molten_artifacts::install_release_snapshot_with_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn install_release_snapshot_with_root(
    root: &molten_artifacts::CapabilityArtifactRoot,
    input: &molten_artifacts::ReleaseSnapshotInstallInput,
) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotInstall> {
    molten_artifacts::install_release_snapshot_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn verify_release_snapshot(
    root: &std::path::Path,
    input: &molten_artifacts::ReleaseSnapshotVerifyInput,
) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotVerifyReceipt> {
    molten_artifacts::verify_release_snapshot_with_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn verify_release_snapshot_with_root(
    root: &molten_artifacts::CapabilityArtifactRoot,
    input: &molten_artifacts::ReleaseSnapshotVerifyInput,
) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotVerifyReceipt> {
    molten_artifacts::verify_release_snapshot_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn set_release_channel(
    root: &std::path::Path,
    input: &molten_artifacts::ReleaseChannelUpdateInput,
) -> crate::failures::Result<molten_artifacts::ReleaseChannelUpdate> {
    molten_artifacts::set_release_channel_with_chunk_store(root, input, &BlocksArtifactChunkStore)
}

pub fn set_release_channel_with_root(
    root: &molten_artifacts::CapabilityArtifactRoot,
    input: &molten_artifacts::ReleaseChannelUpdateInput,
) -> crate::failures::Result<molten_artifacts::ReleaseChannelUpdate> {
    molten_artifacts::set_release_channel_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
}

#[cfg(test)]
mod tests {
    fn test_ref(label: &str) -> String {
        crate::codec::canonical_hash(&crate::codec::record("artifact-root-test-ref", vec![crate::codec::string(label)]))
            .expect("test ref")
    }

    #[test]
    fn large_payload_uses_blocks_chunk_store() {
        let dir = tempfile::tempdir().expect("temp dir");
        let large = preserves::IOValue::new("x".repeat(molten_artifacts::INLINE_PAYLOAD_LIMIT + 512));
        let installed = super::install_artifact(dir.path(), &molten_artifacts::ArtifactInstallInput {
            kind: "doc".to_string(),
            payload: large.clone(),
            schema_refs: vec![test_ref("schema")],
            dependency_refs: Vec::new(),
            effect_manifest_ref: None,
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
            installer_ref: test_ref("installer"),
            capability_refs: vec![test_ref("capability")],
        })
        .expect("install large artifact");
        let manifest_ref = match &installed.artifact.payload {
            molten_artifacts::ArtifactPayloadRef::ContentRef { manifest_ref, .. } => manifest_ref.clone(),
            molten_artifacts::ArtifactPayloadRef::Inline { .. } => panic!("expected content-ref payload"),
        };
        assert_eq!(super::read_payload(dir.path(), &installed.artifact_ref).expect("read large payload"), large);
        let artifact_root = molten_artifacts::open_capability_artifact_root(dir.path()).expect("artifact root");
        let chunk_root =
            crate::local_store::ChunkStoreRoot::open_artifact_chunks(&artifact_root).expect("artifact chunk root");
        let raw = crate::blocks::read_object_with_root(&chunk_root, &manifest_ref).expect("read chunk object");
        assert_eq!(crate::codec::parse_canonical_bytes(&raw.bytes).expect("parse chunk payload"), large);
    }

    fn release_snapshot_input(artifact_refs: Vec<String>) -> molten_artifacts::ReleaseSnapshotInstallInput {
        molten_artifacts::ReleaseSnapshotInstallInput {
            snapshot: molten_artifacts::ReleaseSnapshotDraftInput {
                namespace_scope: "internal/pilot".to_string(),
                snapshot_id: "snapshot-2026-07-09".to_string(),
                artifact_refs,
                artifact_set_ref: Some(test_ref("artifact-set-snapshot")),
                doc_refs: vec![test_ref("doc-snapshot")],
                transcript_refs: vec![test_ref("transcript-snapshot")],
                expected_receipt_refs: vec![test_ref("receipt-snapshot")],
                policy_refs: vec![test_ref("policy-snapshot")],
                provenance_refs: vec![test_ref("provenance-snapshot")],
                source_gate_refs: vec![test_ref("source-gate-snapshot")],
                resource_refs: vec![test_ref("resource-snapshot")],
                compatibility_refs: vec![test_ref("compatibility-snapshot")],
                migration_refs: vec![test_ref("migration-snapshot")],
                upgrade_session_refs: vec![test_ref("upgrade-snapshot")],
                rollback_refs: vec![test_ref("rollback-snapshot")],
                cutover_refs: vec![test_ref("cutover-snapshot")],
                caveats: vec!["pilot-scope".to_string(), "redaction: internal-only".to_string()],
                non_claims: vec!["channel names do not grant authority, deployment, or execution".to_string()],
                redaction_profile_ref: Some(test_ref("redaction-snapshot")),
                signature_refs: vec![test_ref("signature-snapshot")],
                stale_evidence_refs: Vec::new(),
            },
            installer_ref: test_ref("release-installer"),
            capability_refs: vec![test_ref("release-install-capability")],
        }
    }

    #[test]
    fn release_snapshot_caveat_is_searchable_in_inventory() {
        let dir = tempfile::tempdir().expect("temp dir");
        let base = super::install_artifact(dir.path(), &molten_artifacts::ArtifactInstallInput {
            kind: "schema".to_string(),
            payload: crate::codec::record("payload", vec![crate::codec::string("release-base")]),
            schema_refs: vec![test_ref("schema-base")],
            dependency_refs: Vec::new(),
            effect_manifest_ref: None,
            policy_refs: vec![test_ref("policy-base")],
            evidence_refs: vec![test_ref("evidence-base")],
            installer_ref: test_ref("installer-base"),
            capability_refs: vec![test_ref("capability-base")],
        })
        .expect("base artifact");
        let app = super::install_artifact(dir.path(), &molten_artifacts::ArtifactInstallInput {
            kind: "steel".to_string(),
            payload: crate::codec::record("payload", vec![crate::codec::string("release-app")]),
            schema_refs: vec![test_ref("schema-app")],
            dependency_refs: vec![base.artifact_ref.clone()],
            effect_manifest_ref: None,
            policy_refs: vec![test_ref("policy-app")],
            evidence_refs: vec![test_ref("evidence-app")],
            installer_ref: test_ref("installer-app"),
            capability_refs: vec![test_ref("capability-app")],
        })
        .expect("app artifact");
        let installed = super::install_release_snapshot(
            dir.path(),
            &release_snapshot_input(vec![base.artifact_ref, app.artifact_ref]),
        )
        .expect("install release snapshot");
        let verified = super::verify_release_snapshot(dir.path(), &molten_artifacts::ReleaseSnapshotVerifyInput {
            snapshot_ref: installed.artifact_ref.clone(),
            required_caveats: vec!["pilot-scope".to_string()],
        })
        .expect("verify release snapshot");
        assert_eq!(verified.decision, "pass");
        let catalog = crate::inventory::search(dir.path(), None, &crate::inventory::SearchInput {
            root_refs: Vec::new(),
            include_dependencies: true,
            include_dependents: true,
            filters: vec![crate::inventory::Filter::Text(
                "release-snapshot-caveat:pilot-scope".to_string(),
            )],
            visibility: crate::inventory::VisibilityInput::default(),
        })
        .expect("catalog release snapshot caveat search");
        assert_eq!(catalog.items.len(), 1);
    }
}
