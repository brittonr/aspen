pub use molten_cells::*;

struct BlocksCellChunkStore;

impl molten_cells::CellChunkStore for BlocksCellChunkStore {
    fn put_bytes(
        &self,
        chunk_root: &std::path::Path,
        object_kind: &str,
        bytes: &[u8],
        chunk_size_bytes: u64,
    ) -> crate::failures::Result<molten_cells::CellChunkPut> {
        let put = crate::blocks::put_bytes(chunk_root, object_kind, bytes, chunk_size_bytes)?;
        Ok(molten_cells::CellChunkPut {
            manifest_ref: put.manifest_ref,
            receipt_value: put.receipt_value,
        })
    }

    fn read_object(
        &self,
        chunk_root: &std::path::Path,
        manifest_ref: &str,
    ) -> crate::failures::Result<molten_cells::CellChunkRead> {
        let read = crate::blocks::read_object(chunk_root, manifest_ref)?;
        Ok(molten_cells::CellChunkRead { bytes: read.bytes })
    }
}

pub fn put_value(root: &std::path::Path, input: &molten_cells::PutInput) -> crate::failures::Result<molten_cells::Put> {
    molten_cells::put_value_with_chunk_store(root, input, &BlocksCellChunkStore)
}

pub fn get_value(
    root: &std::path::Path,
    namespace: &str,
    key: &str,
    expected_schema_ref: Option<&str>,
    admission: &molten_cells::Admission,
) -> crate::failures::Result<molten_cells::Get> {
    molten_cells::get_value_with_chunk_store(
        molten_cells::GetValueInput {
            root,
            namespace,
            key,
            expected_schema_ref,
            admission,
        },
        &BlocksCellChunkStore,
    )
}

pub fn get_value_with_schema_compatibility(
    input: molten_cells::SchemaCompatibilityGetInput<'_>,
) -> crate::failures::Result<molten_cells::Get> {
    molten_cells::get_value_with_schema_compatibility_and_chunk_store(input, &BlocksCellChunkStore)
}

pub fn get_value_with_migration(
    input: molten_cells::MigrationGetInput<'_>,
) -> crate::failures::Result<molten_cells::Get> {
    molten_cells::get_value_with_migration_and_chunk_store(input, &BlocksCellChunkStore)
}

pub fn migrate_value(
    root: &std::path::Path,
    namespace: &str,
    key: &str,
    migration_recipe_value: &preserves::IOValue,
    admission: &molten_cells::Admission,
) -> crate::failures::Result<molten_cells::Migrate> {
    molten_cells::migrate_value_with_chunk_store(
        molten_cells::MigrateValueInput {
            root,
            namespace,
            key,
            migration_recipe_value,
            admission,
        },
        &BlocksCellChunkStore,
    )
}

pub fn verify_ref(
    root: &std::path::Path,
    storage_ref: &str,
    expected_schema_ref: Option<&str>,
) -> crate::failures::Result<molten_cells::Verify> {
    molten_cells::verify_ref_with_chunk_store(root, storage_ref, expected_schema_ref, &BlocksCellChunkStore)
}

#[cfg(test)]
mod tests {
    #[test]
    fn large_values_use_blocks_chunk_store_and_detect_chunk_tampering() {
        let root = tempfile::tempdir().expect("temp dir");
        let test_ref = |label: &str| {
            crate::codec::canonical_hash(&crate::codec::record("cells-root-test-ref", vec![crate::codec::string(
                label,
            )]))
            .expect("test ref")
        };
        let large = "x".repeat(super::INLINE_VALUE_LIMIT + 128);
        let value = preserves::IOValue::new(large.clone());
        let put = super::put_value(root.path(), &super::PutInput {
            namespace: "large".to_string(),
            key: "payload".to_string(),
            schema_ref: None,
            value,
            producer_ref: test_ref("producer"),
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
            admission: super::Admission::local_fixture("large-root"),
        })
        .expect("put large");
        let parsed = super::parse_entry_ref_value(&put.typed_ref_value).expect("parse typed ref");
        let super::Payload::ContentRef { manifest_ref, .. } = &parsed.payload else {
            panic!("large typed storage value must use chunk manifest ref");
        };
        let chunks_dir = root.path().join("chunks");
        let manifest =
            crate::blocks::read_manifest(&chunks_dir, manifest_ref).expect("read typed storage chunk manifest");
        assert_eq!(manifest.object_kind, "typed-storage-value");
        let get = super::get_value(
            root.path(),
            "large",
            "payload",
            Some(&put.schema_ref),
            &super::Admission::local_fixture("large-root"),
        )
        .expect("get large");
        assert_eq!(get.value.as_string().expect("string").as_ref(), large);

        let chunk_hex = crate::codec::content_ref_hex(&manifest.chunks[0].chunk_ref).expect("chunk hex");
        std::fs::write(chunks_dir.join("chunks").join(format!("blake3_{chunk_hex}.bin")), b"tampered")
            .expect("tamper typed storage chunk");
        let error = super::get_value(
            root.path(),
            "large",
            "payload",
            Some(&put.schema_ref),
            &super::Admission::local_fixture("large-root"),
        )
        .expect_err("tampered chunk denies before typed storage load");
        let message = error.to_string();
        let is_integrity_boundary_mentioned = message.contains("chunk") || message.contains("hash");
        assert!(is_integrity_boundary_mentioned, "{message}");
    }
}
