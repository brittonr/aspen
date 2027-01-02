//! Root-to-root sync of the chunks a destination lacks, with resumable partial-fetch state.

pub fn sync_missing_chunks(
    source_root: &std::path::Path,
    dest_root: &std::path::Path,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkSync> {
    let source_root = crate::blocks::open_capability_chunk_root(source_root)?;
    let dest_root = crate::blocks::open_capability_chunk_root(dest_root)?;
    sync_missing_chunks_with_roots(&source_root, &dest_root, manifest_ref)
}

pub fn sync_missing_chunks_with_roots(
    source_root: &crate::blocks::CapabilityChunkRoot,
    dest_root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<crate::blocks::ChunkSync> {
    crate::blocks::tree::layout::ensure_dirs(dest_root)?;
    let manifest = crate::blocks::read_manifest_with_root(source_root, manifest_ref)?;
    let chunk_refs = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    crate::blocks::tree::registry::deny_unsupported_transform(dest_root, "remote-sync", &manifest, &chunk_refs)?;
    copy_manifest(source_root, dest_root, manifest_ref)?;

    let chunk_size_bytes =
        crate::blocks::tree::limits::chunk_size_to_usize(manifest.chunk_size_bytes, "manifest chunk size")?;
    let scan = scan_refs(dest_root, &manifest, chunk_size_bytes)?;
    crate::blocks::tree::registry::update::index_set_partial_fetch(
        dest_root,
        crate::blocks::tree::registry::update::PartialFetchChange {
            manifest_ref: &manifest.manifest_ref,
            status: "in-progress",
            missing_before: &scan.missing_before,
            fetched: &[],
        },
    )?;
    crate::blocks::tree::registry::update::index_set_manifest_chunk_availability(
        dest_root,
        &manifest,
        &scan.already_available,
        &scan.missing_before,
        None,
    )?;

    let fetched_chunks = copy_refs(CopyInput {
        source_root,
        dest_root,
        manifest: &manifest,
        chunk_size_bytes,
        missing_before: &scan.missing_before,
    })?;
    crate::blocks::verify_manifest_with_root(dest_root, manifest_ref)?;
    let receipt_value = sync_receipt(&manifest.manifest_ref, &scan.missing_before, &fetched_chunks);
    let available_after = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    crate::blocks::tree::registry::update::index_set_manifest_chunk_availability(
        dest_root,
        &manifest,
        &available_after,
        &[],
        Some(&receipt_value),
    )?;
    crate::blocks::tree::registry::update::index_set_partial_fetch(
        dest_root,
        crate::blocks::tree::registry::update::PartialFetchChange {
            manifest_ref: &manifest.manifest_ref,
            status: "complete",
            missing_before: &scan.missing_before,
            fetched: &fetched_chunks,
        },
    )?;
    debug_assert_eq!(fetched_chunks.len(), scan.missing_before.len());
    debug_assert_eq!(available_after.len(), manifest.chunks.len());
    Ok(crate::blocks::ChunkSync {
        manifest_ref: manifest.manifest_ref,
        missing_before: scan.missing_before,
        fetched_chunks,
        receipt_value,
    })
}

/// Copies the canonical manifest bytes into the destination root, refusing a corrupted existing
/// copy.
fn copy_manifest(
    source_root: &crate::blocks::CapabilityChunkRoot,
    dest_root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<()> {
    let manifest_bytes = source_root.root().read(&crate::blocks::tree::layout::manifest_path(manifest_ref)?)?;
    crate::blocks::tree::layout::write_immutable_bytes(
        &crate::blocks::tree::layout::ImmutableWrite {
            root: dest_root,
            receipt_root: dest_root,
            path: &crate::blocks::tree::layout::manifest_path(manifest_ref)?,
            bytes: &manifest_bytes,
            expected_ref: manifest_ref,
        },
        crate::codec::parse_canonical_bytes,
    )?;
    Ok(())
}

fn sync_receipt(manifest_ref: &str, missing_before: &[String], fetched_chunks: &[String]) -> preserves::IOValue {
    crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
        operation: "remote-sync",
        decision: "pass",
        manifest_ref: Some(manifest_ref),
        chunk_refs: fetched_chunks,
        checks: vec![
            ("manifest-identity-preserved", "pass"),
            ("missing-chunk-calculation", "pass"),
            ("redb-partial-fetch-state", "pass"),
            ("resumable-fetch", "pass"),
            ("streaming-chunk-verification", "pass"),
        ],
        details: vec![
            crate::codec::record("missing-before", vec![crate::blocks::tree::wire::encode::string_sequence(
                missing_before,
            )]),
            crate::codec::record("fetched", vec![crate::blocks::tree::wire::encode::string_sequence(fetched_chunks)]),
        ],
    })
}

pub(super) struct Scan {
    pub(super) missing_before: Vec<String>,
    pub(super) already_available: Vec<String>,
}

fn scan_refs(
    dest_root: &crate::blocks::CapabilityChunkRoot,
    manifest: &crate::blocks::ChunkManifest,
    chunk_size_bytes: usize,
) -> crate::failures::Result<Scan> {
    let mut missing_before = Vec::new();
    let mut already_available = Vec::new();
    for chunk in &manifest.chunks {
        if !crate::blocks::tree::layout::needs_chunk_copy(dest_root, chunk)? {
            crate::blocks::read_verified_chunk(dest_root, chunk, chunk_size_bytes)?;
            crate::bounded::push(
                &mut already_available,
                chunk.chunk_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                "chunk store already available chunks",
            )?;
        } else {
            crate::bounded::push(
                &mut missing_before,
                chunk.chunk_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                "chunk store missing-before chunks",
            )?;
        }
    }
    debug_assert_eq!(missing_before.len().saturating_add(already_available.len()), manifest.chunks.len());
    debug_assert!(missing_before.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    Ok(Scan {
        missing_before,
        already_available,
    })
}

struct CopyInput<'a> {
    source_root: &'a crate::blocks::CapabilityChunkRoot,
    dest_root: &'a crate::blocks::CapabilityChunkRoot,
    manifest: &'a crate::blocks::ChunkManifest,
    chunk_size_bytes: usize,
    missing_before: &'a [String],
}

fn copy_refs(input: CopyInput<'_>) -> crate::failures::Result<Vec<String>> {
    let mut fetched_chunks = Vec::new();
    for chunk_ref in input.missing_before {
        let chunk =
            input.manifest.chunks.iter().find(|candidate| &candidate.chunk_ref == chunk_ref).ok_or_else(|| {
                crate::failures::Failure::invalid_harness(format!("manifest missing expected chunk {chunk_ref}"))
            })?;
        let bytes = crate::blocks::read_verified_chunk(input.source_root, chunk, input.chunk_size_bytes)?;
        store_fetched_chunk(input.dest_root, chunk, &bytes, input.chunk_size_bytes)?;
        crate::bounded::push(
            &mut fetched_chunks,
            chunk.chunk_ref.clone(),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store fetched chunks",
        )?;
        crate::blocks::tree::registry::update::index_set_partial_fetch(
            input.dest_root,
            crate::blocks::tree::registry::update::PartialFetchChange {
                manifest_ref: &input.manifest.manifest_ref,
                status: "in-progress",
                missing_before: input.missing_before,
                fetched: &fetched_chunks,
            },
        )?;
    }
    debug_assert_eq!(fetched_chunks.len(), input.missing_before.len());
    debug_assert!(fetched_chunks.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    Ok(fetched_chunks)
}

/// Stores one verified fetched chunk in the destination root as an immutable member: published
/// whole when absent, repaired when torn, verified when another writer stored it meanwhile.
pub(super) fn store_fetched_chunk(
    dest_root: &crate::blocks::CapabilityChunkRoot,
    chunk: &crate::blocks::ChunkRef,
    bytes: &[u8],
    chunk_size_bytes: usize,
) -> crate::failures::Result<()> {
    let path = crate::blocks::tree::layout::chunk_path(&chunk.chunk_ref)?;
    let write = crate::blocks::tree::layout::ImmutableWrite {
        root: dest_root,
        receipt_root: dest_root,
        path: &path,
        bytes,
        expected_ref: &chunk.chunk_ref,
    };
    crate::blocks::tree::layout::store_member(&write, |existing| {
        crate::blocks::tree::integrity::verify_existing_chunk(
            existing,
            &chunk.chunk_ref,
            chunk.length_bytes,
            chunk_size_bytes,
        )
    })?;
    Ok(())
}
