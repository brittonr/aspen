use super::*;

pub const INLINE_PAYLOAD_LIMIT: usize = 4096;
pub const ARTIFACT_IDENTITY_HASH_ALGORITHM: &str = "blake3";
pub const RELEASE_SNAPSHOT_ARTIFACT_KIND: &str = "release-snapshot";

pub type CapabilityArtifactRoot = molten_local_materialization::local_store::ArtifactStoreRoot;

pub fn open_capability_artifact_root(root: &Path) -> Result<CapabilityArtifactRoot> {
    molten_local_materialization::local_store::ArtifactStoreRoot::open(root)
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ArtifactPayloadRef {
    Inline { value_ref: String, length_bytes: u64 },
    ContentRef { manifest_ref: String, length_bytes: u64 },
}
