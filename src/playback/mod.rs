pub use molten_playback::*;

struct BlocksChunkStore;

impl molten_playback::PlaybackChunkStore for BlocksChunkStore {
    fn put_bytes(
        &self,
        chunk_root: &std::path::Path,
        object_kind: &str,
        bytes: &[u8],
        chunk_size_bytes: u64,
    ) -> crate::failures::Result<molten_playback::ChunkPut> {
        let put = crate::blocks::put_bytes(chunk_root, object_kind, bytes, chunk_size_bytes)?;
        Ok(molten_playback::ChunkPut {
            manifest_ref: put.manifest_ref,
        })
    }

    fn range_read(
        &self,
        chunk_root: &std::path::Path,
        manifest_ref: &str,
        range: molten_playback::ByteRange,
    ) -> crate::failures::Result<molten_playback::ChunkRangeRead> {
        let read = crate::blocks::range_read(chunk_root, manifest_ref, crate::blocks::ChunkByteRange {
            offset_bytes: range.offset_bytes,
            length_bytes: range.length_bytes,
        })?;
        Ok(molten_playback::ChunkRangeRead {
            bytes: read.bytes,
            receipt_value: read.receipt_value,
        })
    }
}

pub fn replay_snapshot_manifest_bundle(
    chunk_root: &std::path::Path,
    variant: molten_playback::ReplayFixtureVariant,
) -> crate::failures::Result<molten_playback::ReplaySnapshotManifestBundle> {
    molten_playback::replay_snapshot_manifest_bundle_with(chunk_root, variant, &BlocksChunkStore)
}

#[cfg(test)]
mod tests {
    #[test]
    fn replay_snapshot_manifest_bundle_uses_blocks_chunk_store() {
        let dir = tempfile::tempdir().expect("temp dir");
        let bundle = super::replay_snapshot_manifest_bundle(
            dir.path(),
            molten_playback::ReplayFixtureVariant::ChangedEffectResponse,
        )
        .expect("snapshot manifest bundle");
        assert!(bundle.bundle_ref.starts_with("blake3:"));
        assert!(bundle.effect_log_manifest_ref.starts_with("blake3:"));
        let first_divergence_manifest_ref =
            bundle.first_divergence_manifest_ref.as_ref().expect("first divergence manifest ref");
        assert!(first_divergence_manifest_ref.starts_with("blake3:"));
        let effect_log_read =
            crate::blocks::read_object(dir.path(), &bundle.effect_log_manifest_ref).expect("read effect log");
        assert!(crate::codec::parse_canonical_bytes(&effect_log_read.bytes).is_ok());
        let range =
            crate::blocks::range_read(dir.path(), first_divergence_manifest_ref, crate::blocks::ChunkByteRange {
                offset_bytes: 0,
                length_bytes: 16,
            })
            .expect("partial range");
        assert_eq!(range.bytes.len(), 16);
    }
}
