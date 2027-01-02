//! Manifest reads, object reads, manifest verification, and missing-chunk scans.

pub fn read_manifest(
    root: &std::path::Path,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkManifest> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    read_manifest_with_root(&root, manifest_ref)
}

pub fn read_manifest_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkManifest> {
    let bytes = root.root().read(&crate::blocks::tree::layout::manifest_path(manifest_ref)?)?;
    let value = crate::codec::parse_canonical_bytes(&bytes)?;
    crate::blocks::parse_manifest_value(&value, Some(manifest_ref))
}

pub(in crate::blocks) struct AdmittedManifestRead<'a> {
    pub(in crate::blocks) operation: &'a str,
    pub(in crate::blocks) manifest_ref: &'a str,
}

/// Reads `manifest_ref` for `operation`, recording a denial receipt when the manifest is missing or
/// invalid.
pub(in crate::blocks) fn read_admitted_manifest(
    root: &crate::blocks::CapabilityChunkRoot,
    read: AdmittedManifestRead<'_>,
) -> crate::failures::Result<crate::blocks::ChunkManifest> {
    match read_manifest_with_root(root, read.manifest_ref) {
        Ok(manifest) => Ok(manifest),
        Err(error) => {
            let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
                read.operation,
                Some(read.manifest_ref),
                &[],
                error.to_string(),
                vec![
                    ("manifest-ref-binding", "fail"),
                    ("deny-missing-or-invalid-manifest", "pass"),
                ],
            );
            crate::blocks::tree::registry::receipt(root, &receipt_value)?;
            Err(error)
        }
    }
}

pub fn verify_manifest(
    root: &std::path::Path,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkVerify> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    verify_manifest_with_root(&root, manifest_ref)
}

pub fn verify_manifest_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkVerify> {
    let manifest = read_admitted_manifest(root, AdmittedManifestRead {
        operation: "chunk-verify",
        manifest_ref,
    })?;
    let chunk_refs = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    crate::blocks::tree::registry::deny_unsupported_transform(root, "chunk-verify", &manifest, &chunk_refs)?;
    if let Err(error) = crate::blocks::tree::integrity::verify_manifest_chunks(root, &manifest) {
        let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
            "chunk-verify",
            Some(&manifest.manifest_ref),
            &chunk_refs,
            error.to_string(),
            vec![("chunk-hash-length", "fail"), ("deny-corrupt-or-missing-chunk", "pass")],
        );
        crate::blocks::tree::registry::receipt(root, &receipt_value)?;
        return Err(error);
    }
    let receipt_value =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "chunk-verify",
            decision: "pass",
            manifest_ref: Some(&manifest.manifest_ref),
            chunk_refs: &chunk_refs,
            checks: vec![
                ("manifest-ref-binding", "pass"),
                ("chunk-hash-length", "pass"),
                ("chunk-order-root", "pass"),
                ("reconstructed-total-length", "pass"),
                ("redb-index-availability", "pass"),
            ],
            details: vec![crate::codec::record("total-len", vec![crate::codec::u64_value(
                manifest.total_len,
            )])],
        });
    crate::blocks::tree::registry::update::index_manifest_available(root, &manifest, &receipt_value)?;
    debug_assert_eq!(manifest.manifest_ref, manifest_ref);
    debug_assert_eq!(chunk_refs.len(), manifest.chunks.len());
    Ok(crate::blocks::ChunkVerify {
        manifest_ref: manifest.manifest_ref,
        total_len: manifest.total_len,
        chunk_refs,
        receipt_value,
    })
}

pub fn read_object(root: &std::path::Path, manifest_ref: &str) -> crate::failures::Result<crate::blocks::ChunkRead> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    read_object_with_root(&root, manifest_ref)
}

pub fn read_object_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkRead> {
    let manifest = read_admitted_manifest(root, AdmittedManifestRead {
        operation: "fetch",
        manifest_ref,
    })?;
    let chunk_refs = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    crate::blocks::tree::registry::deny_unsupported_transform(root, "fetch", &manifest, &chunk_refs)?;
    let bytes = match crate::blocks::tree::integrity::reconstruct_object(root, &manifest) {
        Ok(bytes) => bytes,
        Err(error) => {
            let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
                "fetch",
                Some(&manifest.manifest_ref),
                &chunk_refs,
                error.to_string(),
                vec![
                    ("streaming-chunk-verification", "fail"),
                    ("deny-corrupt-or-missing-chunk", "pass"),
                ],
            );
            crate::blocks::tree::registry::receipt(root, &receipt_value)?;
            return Err(error);
        }
    };
    let receipt_value =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "fetch",
            decision: "pass",
            manifest_ref: Some(&manifest.manifest_ref),
            chunk_refs: &chunk_refs,
            checks: vec![
                ("manifest-ref-binding", "pass"),
                ("streaming-chunk-verification", "pass"),
                ("reconstructed-total-length", "pass"),
                ("redb-index-availability", "pass"),
            ],
            details: vec![crate::codec::record("total-len", vec![crate::codec::u64_value(
                bytes.len() as u64,
            )])],
        });
    crate::blocks::tree::registry::update::index_manifest_available(root, &manifest, &receipt_value)?;
    debug_assert_eq!(manifest.manifest_ref, manifest_ref);
    debug_assert!(u64::try_from(bytes.len()).is_ok_and(|len| len == manifest.total_len));
    Ok(crate::blocks::ChunkRead {
        manifest_ref: manifest.manifest_ref,
        bytes,
        receipt_value,
    })
}

pub fn missing_chunks(root: &std::path::Path, manifest_ref: &str) -> crate::failures::Result<Vec<String>> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    missing_chunks_with_root(&root, manifest_ref)
}

pub fn missing_chunks_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<Vec<String>> {
    let manifest = read_manifest_with_root(root, manifest_ref)?;
    let mut missing = Vec::new();
    let mut available = Vec::new();
    for chunk in &manifest.chunks {
        if root.root().try_exists(&crate::blocks::tree::layout::chunk_path(&chunk.chunk_ref)?)? {
            crate::bounded::push(
                &mut available,
                chunk.chunk_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                "chunk store available chunks",
            )?;
        } else {
            crate::bounded::push(
                &mut missing,
                chunk.chunk_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                "chunk store missing chunks",
            )?;
        }
    }
    crate::blocks::tree::registry::update::index_set_manifest_chunk_availability(
        root, &manifest, &available, &missing, None,
    )?;
    debug_assert_eq!(available.len().saturating_add(missing.len()), manifest.chunks.len());
    debug_assert!(missing.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    Ok(missing)
}
