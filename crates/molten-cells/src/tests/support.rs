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

pub(super) fn get_value(
    root: &Path,
    namespace: &str,
    key: &str,
    expected_schema_ref: Option<&str>,
    admission: &Admission,
) -> Result<Get> {
    get_value_with_chunk_store(
        GetValueInput {
            root,
            namespace,
            key,
            expected_schema_ref,
            admission,
        },
        &InMemoryCellChunkStore::default(),
    )
}

pub(super) fn get_value_with_schema_compatibility(input: SchemaCompatibilityGetInput<'_>) -> Result<Get> {
    get_value_with_schema_compatibility_and_chunk_store(input, &InMemoryCellChunkStore::default())
}

pub(super) fn get_value_with_migration(input: MigrationGetInput<'_>) -> Result<Get> {
    get_value_with_migration_and_chunk_store(input, &InMemoryCellChunkStore::default())
}

pub(super) fn migrate_value(
    root: &Path,
    namespace: &str,
    key: &str,
    migration_recipe_value: &IoValue,
    admission: &Admission,
) -> Result<Migrate> {
    migrate_value_with_chunk_store(
        MigrateValueInput {
            root,
            namespace,
            key,
            migration_recipe_value,
            admission,
        },
        &InMemoryCellChunkStore::default(),
    )
}

pub(super) fn verify_ref(root: &Path, storage_ref: &str, expected_schema_ref: Option<&str>) -> Result<Verify> {
    verify_ref_with_chunk_store(root, storage_ref, expected_schema_ref, &InMemoryCellChunkStore::default())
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
