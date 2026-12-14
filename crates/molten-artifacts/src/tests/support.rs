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
        _chunk_size: u64,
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
            return Err(MoltenError::invalid_harness(format!(
                "in-memory artifact chunk object {manifest_ref} not found"
            )));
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
