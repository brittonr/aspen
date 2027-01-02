use super::*;

#[derive(Default)]
pub(super) struct InMemoryArtifactChunkStore {
    objects: std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>>,
}

impl molten_artifacts::ArtifactChunkStore for InMemoryArtifactChunkStore {
    fn put_bytes_with_root(
        &self,
        _chunk_root: &molten_local_materialization::local_store::ChunkStoreRoot,
        object_kind: &str,
        bytes: &[u8],
        _chunk_bytes: u64,
    ) -> Result<molten_artifacts::ArtifactChunkPut> {
        let manifest_value =
            record("in-memory-artifact-chunk-manifest", vec![string(object_kind), IoValue::bytes(bytes.to_vec())]);
        let manifest_ref = canonical_hash(&manifest_value)?;
        self.objects.borrow_mut().insert(manifest_ref.clone(), bytes.to_vec());
        let receipt_value = record("in-memory-artifact-chunk-receipt", vec![string(&manifest_ref)]);
        Ok(molten_artifacts::ArtifactChunkPut {
            manifest_ref,
            receipt_value,
        })
    }

    fn read_object_with_root(
        &self,
        _chunk_root: &molten_local_materialization::local_store::ChunkStoreRoot,
        manifest_ref: &str,
    ) -> Result<molten_artifacts::ArtifactChunkRead> {
        let objects = self.objects.borrow();
        let Some(bytes) = objects.get(manifest_ref) else {
            return Err(Failure::invalid_harness(format!("in-memory artifact chunk object {manifest_ref} not found")));
        };
        Ok(molten_artifacts::ArtifactChunkRead { bytes: bytes.clone() })
    }
}

pub(super) fn parse_text(source: &str) -> Result<IoValue> {
    molten_preserves_shell::parse_text(source)
}

pub(super) struct IdentityFixture<'a> {
    pub mode: &'a str,
    pub label: &'a str,
    pub shape: &'a IoValue,
    pub brand_ref: Option<String>,
}

pub(super) struct SchemaIdentityFixture<'a> {
    pub mode: &'a str,
    pub schema_ref: &'a str,
    pub shape: &'a IoValue,
    pub brand_ref: Option<String>,
}

pub(super) fn identity(fixture: IdentityFixture<'_>) -> Identity {
    identity_with_schema(SchemaIdentityFixture {
        mode: fixture.mode,
        schema_ref: &test_ref(&format!("schema-{}", fixture.label)),
        shape: fixture.shape,
        brand_ref: fixture.brand_ref,
    })
}

pub(super) fn identity_with_schema(fixture: SchemaIdentityFixture<'_>) -> Identity {
    let value = identity_value(&IdentityInput {
        mode: fixture.mode.to_string(),
        schema_ref: fixture.schema_ref.to_string(),
        shape: fixture.shape.clone(),
        brand_ref: fixture.brand_ref,
        metadata_refs: vec![test_ref("metadata")],
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("identity value");
    parse_identity(&value).expect("identity")
}

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("schema-identity-test-ref", vec![string(label)])).expect("test ref")
}

pub(super) fn temp_dir(name: &str) -> tempfile::TempDir {
    tempfile::Builder::new().prefix(&format!("molten-{name}-")).tempdir().expect("create temp dir")
}
