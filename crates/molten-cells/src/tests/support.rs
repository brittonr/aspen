use super::*;

pub(super) struct TestTempDir(tempfile::TempDir);

impl std::ops::Deref for TestTempDir {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        self.0.path()
    }
}

impl AsRef<Path> for TestTempDir {
    fn as_ref(&self) -> &Path {
        self.0.path()
    }
}

#[derive(Debug, Clone)]
pub(super) struct StoredCellChunk {
    pub(super) object_kind: String,
    pub(super) bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct InMemoryCellChunkStore {
    objects: std::cell::RefCell<std::collections::BTreeMap<String, StoredCellChunk>>,
}

impl InMemoryCellChunkStore {
    pub(super) fn object_kind(&self, manifest_ref: &str) -> Option<String> {
        self.objects.borrow().get(manifest_ref).map(|entry| entry.object_kind.clone())
    }

    pub(super) fn tamper(&self, manifest_ref: &str, replacement: &[u8]) {
        if let Some(entry) = self.objects.borrow_mut().get_mut(manifest_ref) {
            entry.bytes = replacement.to_vec();
        }
    }
}

impl CellChunkStore for InMemoryCellChunkStore {
    fn put_bytes(
        &self,
        _chunk_root: &Path,
        object_kind: &str,
        bytes: &[u8],
        _chunk_bytes: u64,
    ) -> Result<CellChunkPut> {
        let manifest_value =
            record("in-memory-cell-chunk-manifest", vec![string(object_kind), IoValue::bytes(bytes.to_vec())]);
        let manifest_ref = canonical_hash(&manifest_value)?;
        self.objects.borrow_mut().insert(manifest_ref.clone(), StoredCellChunk {
            object_kind: object_kind.to_string(),
            bytes: bytes.to_vec(),
        });
        let receipt_value = record("in-memory-cell-chunk-receipt", vec![string(&manifest_ref)]);
        Ok(CellChunkPut {
            manifest_ref,
            receipt_value,
        })
    }

    fn read_object(&self, _chunk_root: &Path, manifest_ref: &str) -> Result<CellChunkRead> {
        let objects = self.objects.borrow();
        let Some(entry) = objects.get(manifest_ref) else {
            return Err(Failure::invalid_harness(format!("in-memory cell chunk object {manifest_ref} not found")));
        };
        Ok(CellChunkRead {
            bytes: entry.bytes.clone(),
        })
    }
}

pub(super) fn put_value(root: &Path, input: &PutInput) -> Result<Put> {
    put_value_with_chunk_store(root, input, &InMemoryCellChunkStore::default())
}

pub(super) struct ParsedIdSpec<'a> {
    pub(super) mode: &'a str,
    pub(super) schema_ref: String,
    pub(super) shape: IoValue,
    pub(super) metadata_label: &'a str,
    pub(super) context: &'a str,
}

pub(super) struct SchemaPair<'a> {
    pub(super) from_schema_ref: &'a str,
    pub(super) to_schema_ref: &'a str,
}

pub(super) fn get_value(input: GetValueInput<'_>) -> Result<Get> {
    get_value_with_chunk_store(input, &InMemoryCellChunkStore::default())
}

pub(super) fn get_value_with_schema_compatibility(input: SchemaCompatibilityGetInput<'_>) -> Result<Get> {
    get_value_with_schema_compatibility_and_chunk_store(input, &InMemoryCellChunkStore::default())
}

pub(super) fn get_value_with_migration(input: MigrationGetInput<'_>) -> Result<Get> {
    get_value_with_migration_and_chunk_store(input, &InMemoryCellChunkStore::default())
}

pub(super) fn migrate_value(input: MigrateValueInput<'_>) -> Result<Migrate> {
    migrate_value_with_chunk_store(input, &InMemoryCellChunkStore::default())
}

pub(super) fn verify_ref(root: &Path, storage_ref: &str, expected_schema_ref: Option<&str>) -> Result<Verify> {
    verify_ref_with_chunk_store(root, storage_ref, expected_schema_ref, &InMemoryCellChunkStore::default())
}

pub(super) fn assert_lazy_load(root: &Path, admission: &Admission) {
    let lazy_value = molten_preserves_shell::parse_text("<profile \"bob\" 9>").expect("parse lazy value");
    let lazy_put = put_value(root, &PutInput {
        namespace: "profiles".to_string(),
        key: "bob".to_string(),
        schema_ref: None,
        value: lazy_value.clone(),
        producer_ref: test_ref("producer"),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        admission: admission.clone(),
    })
    .expect("put lazy source");
    let lazy_target_schema_ref = test_ref("profile-v3-schema");
    let lazy_recipe = migration_recipe_value(&MigrationRecipeInput {
        source_schema_ref: lazy_put.schema_ref,
        target_schema_ref: lazy_target_schema_ref.clone(),
        transformer_ref: test_ref("lazy-transformer"),
        transformer_kind: "identity".to_string(),
        mode: "lazy-on-read".to_string(),
        policy_refs: vec![test_ref("lazy-policy")],
        evidence_refs: vec![test_ref("lazy-evidence")],
    })
    .expect("lazy recipe");
    let lazy_loaded = get_value_with_migration(MigrationGetInput {
        root,
        namespace: "profiles",
        key: "bob",
        expected_schema_ref: &lazy_target_schema_ref,
        migration_recipe_value: &lazy_recipe,
        admission,
    })
    .expect("lazy migration load");
    assert_eq!(lazy_loaded.value, lazy_value);
    assert_eq!(lazy_loaded.typed_ref.schema_ref, lazy_target_schema_ref);
}

pub(super) fn default_typed_ref_checks() -> &'static [&'static str] {
    &[
        "typed-durable-ref",
        "schema-ref-binding",
        "schema-identity-binding",
        "value-ref-binding",
        "producer-artifact-binding",
        "intended-consumer-binding",
        "handler-profile-binding",
        "capability-binding",
        "retention-binding",
        "provenance-binding",
        "evidence-binding",
        "decoder-artifact-admission",
        "handle-not-authority",
        "no-raw-memory-layout",
        "no-function-serialization",
    ]
}

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("typed-storage-test-ref", vec![string(label)])).expect("test ref")
}

pub(super) fn temp_dir(name: &str) -> TestTempDir {
    TestTempDir(tempfile::Builder::new().prefix(&format!("molten-{name}-")).tempdir().expect("create temp dir"))
}
