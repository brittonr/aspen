use super::*;

pub const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = 64 * 1024;
const _: () = assert!(DEFAULT_FIXED_V1_CHUNK_SIZE > 0);

pub const INLINE_VALUE_LIMIT: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellChunkPut {
    pub manifest_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellChunkRead {
    pub bytes: Vec<u8>,
}

/// Port seam decoupling large typed-storage cell payloads from the root `blocks` chunk store.
pub trait CellChunkStore {
    fn put_bytes(&self, chunk_root: &Path, object_kind: &str, bytes: &[u8], chunk_size: u64) -> Result<CellChunkPut>;

    fn read_object(&self, chunk_root: &Path, manifest_ref: &str) -> Result<CellChunkRead>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission {
    pub actor_ref: String,
    pub capability_ref: String,
    pub policy_ref: String,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

impl Admission {
    pub fn local_fixture(label: &str) -> Self {
        Self {
            actor_ref: local_ref(LocalRefTag {
                kind: "storage-actor",
                label,
            }),
            capability_ref: local_ref(LocalRefTag {
                kind: "storage-capability",
                label,
            }),
            policy_ref: local_ref(LocalRefTag {
                kind: "storage-policy",
                label,
            }),
            resource_refs: vec![local_ref(LocalRefTag {
                kind: "storage-resource",
                label,
            })],
            evidence_refs: vec![local_ref(LocalRefTag {
                kind: "storage-evidence",
                label,
            })],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutInput {
    pub namespace: String,
    pub key: String,
    pub schema_ref: Option<String>,
    pub value: IoValue,
    pub producer_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub admission: Admission,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationRecipeInput {
    pub source_schema_ref: String,
    pub target_schema_ref: String,
    pub transformer_ref: String,
    pub transformer_kind: String,
    pub mode: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

pub struct SchemaCompatibilityGetInput<'a> {
    pub root: &'a Path,
    pub namespace: &'a str,
    pub key: &'a str,
    pub expected_schema_ref: &'a str,
    pub schema_compatibility_value: &'a IoValue,
    pub admission: &'a Admission,
}

pub struct MigrationGetInput<'a> {
    pub root: &'a Path,
    pub namespace: &'a str,
    pub key: &'a str,
    pub expected_schema_ref: &'a str,
    pub migration_recipe_value: &'a IoValue,
    pub admission: &'a Admission,
}
