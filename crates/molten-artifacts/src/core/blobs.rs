use super::super::*;

pub const DEFAULT_ARTIFACT_CHUNK_SIZE: u64 = 64 * 1024;

const _: () = assert!(DEFAULT_ARTIFACT_CHUNK_SIZE > 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactChunkPut {
    pub manifest_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactChunkRead {
    pub bytes: Vec<u8>,
}

/// Port seam decoupling artifact payload chunk storage from the root `blocks` chunk store.
pub trait ArtifactChunkStore {
    fn put_bytes_with_root(
        &self,
        chunk_root: &molten_local_materialization::local_store::ChunkStoreRoot,
        object_kind: &str,
        bytes: &[u8],
        chunk_size: u64,
    ) -> Result<ArtifactChunkPut>;

    fn read_object_with_root(
        &self,
        chunk_root: &molten_local_materialization::local_store::ChunkStoreRoot,
        manifest_ref: &str,
    ) -> Result<ArtifactChunkRead>;
}
