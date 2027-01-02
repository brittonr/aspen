//! Iroh publish: copies the verified manifest and chunk blobs into the Iroh root and writes the
//! local ticket.

struct HeadInput<'a> {
    store_root: &'a crate::blocks::CapabilityChunkRoot,
    iroh_root: &'a crate::blocks::CapabilityChunkRoot,
    manifest: &'a crate::blocks::ChunkManifest,
    chunk_refs: &'a [String],
}

fn write_head(input: HeadInput<'_>) -> crate::failures::Result<String> {
    let manifest_bytes = input
        .store_root
        .root()
        .read(&crate::blocks::tree::layout::manifest_path(&input.manifest.manifest_ref)?)?;
    let manifest_blob_ref = crate::blocks::tree::integrity::hash_blob_bytes(&manifest_bytes);
    if manifest_blob_ref != input.manifest.manifest_ref {
        let message = format!(
            "Iroh manifest blob ref {manifest_blob_ref} does not preserve manifest identity {}",
            input.manifest.manifest_ref
        );
        let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
            "iroh-publish",
            Some(&input.manifest.manifest_ref),
            input.chunk_refs,
            &message,
            vec![
                ("manifest-identity-preserved", "fail"),
                ("transport-does-not-grant-trust", "pass"),
            ],
        );
        crate::blocks::tree::registry::receipt(input.store_root, &receipt_value)?;
        return Err(crate::failures::Failure::invalid_harness(message));
    }
    crate::blocks::tree::layout::write_immutable_blob(&crate::blocks::tree::layout::ImmutableWrite {
        root: input.iroh_root,
        receipt_root: input.store_root,
        path: &crate::blocks::tree::layout::iroh_blob_path(&manifest_blob_ref)?,
        bytes: &manifest_bytes,
        expected_ref: &manifest_blob_ref,
    })?;
    debug_assert_eq!(manifest_blob_ref, input.manifest.manifest_ref);
    debug_assert!(!manifest_bytes.is_empty());
    Ok(manifest_blob_ref)
}

struct PartsInput<'a> {
    store_root: &'a crate::blocks::CapabilityChunkRoot,
    iroh_root: &'a crate::blocks::CapabilityChunkRoot,
    manifest: &'a crate::blocks::ChunkManifest,
    chunk_refs: &'a [String],
    chunk_size_bytes: usize,
}

fn record_part_denial(input: &PartsInput<'_>, error: &crate::failures::Failure) -> crate::failures::Result<()> {
    let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
        "iroh-publish",
        Some(&input.manifest.manifest_ref),
        input.chunk_refs,
        error.to_string(),
        vec![
            ("streaming-chunk-verification", "fail"),
            ("deny-corrupt-or-missing-chunk", "pass"),
        ],
    );
    crate::blocks::tree::registry::receipt(input.store_root, &receipt_value)
}

fn write_parts(
    input: PartsInput<'_>,
) -> crate::failures::Result<Vec<crate::blocks::tree::exchange::token::IrohChunkBlob>> {
    let mut chunk_blobs = Vec::new();
    for chunk in &input.manifest.chunks {
        let bytes = match crate::blocks::read_verified_chunk(input.store_root, chunk, input.chunk_size_bytes) {
            Ok(bytes) => bytes,
            Err(error) => {
                record_part_denial(&input, &error)?;
                return Err(error);
            }
        };
        let blob_ref = crate::blocks::tree::integrity::hash_blob_bytes(&bytes);
        crate::blocks::tree::layout::write_immutable_blob(&crate::blocks::tree::layout::ImmutableWrite {
            root: input.iroh_root,
            receipt_root: input.store_root,
            path: &crate::blocks::tree::layout::iroh_blob_path(&blob_ref)?,
            bytes: &bytes,
            expected_ref: &blob_ref,
        })?;
        crate::bounded::push(
            &mut chunk_blobs,
            crate::blocks::tree::exchange::token::IrohChunkBlob {
                chunk_ref: chunk.chunk_ref.clone(),
                blob_ref,
                length_bytes: chunk.length_bytes,
            },
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store Iroh chunk blobs",
        )?;
    }
    debug_assert_eq!(chunk_blobs.len(), input.manifest.chunks.len());
    debug_assert!(chunk_blobs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    Ok(chunk_blobs)
}

struct FinishInput<'a> {
    store_root: &'a crate::blocks::CapabilityChunkRoot,
    iroh_root: &'a crate::blocks::CapabilityChunkRoot,
    node: &'a str,
    manifest: crate::blocks::ChunkManifest,
    manifest_blob_ref: String,
    chunk_blobs: Vec<crate::blocks::tree::exchange::token::IrohChunkBlob>,
    chunk_refs: &'a [String],
}

fn finish_pass(input: FinishInput<'_>) -> crate::failures::Result<crate::blocks::ChunkIrohPublish> {
    let ticket_value = crate::blocks::tree::exchange::token::iroh_ticket_value(
        crate::blocks::tree::exchange::token::IrohTicketHead {
            manifest_ref: &input.manifest.manifest_ref,
            manifest_blob_ref: &input.manifest_blob_ref,
        },
        &input.chunk_blobs,
    );
    let ticket_ref = crate::codec::canonical_hash(&ticket_value)?;
    crate::blocks::tree::layout::write_immutable_bytes(
        &crate::blocks::tree::layout::ImmutableWrite {
            root: input.iroh_root,
            receipt_root: input.store_root,
            path: &crate::blocks::tree::layout::iroh_ticket_path(&input.manifest.manifest_ref)?,
            bytes: &crate::codec::canonical_bytes(&ticket_value)?,
            expected_ref: &ticket_ref,
        },
        crate::codec::parse_canonical_bytes,
    )?;
    let ticket = format!("iroh-local-chunk:{}", input.manifest.manifest_ref);
    let chunk_blob_refs = input.chunk_blobs.iter().map(|chunk| chunk.blob_ref.clone()).collect::<Vec<_>>();
    let receipt_value =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "iroh-publish",
            decision: "pass",
            manifest_ref: Some(&input.manifest.manifest_ref),
            chunk_refs: input.chunk_refs,
            checks: vec![
                ("manifest-identity-preserved", "pass"),
                ("chunk-blob-verification", "pass"),
                ("iroh-location-hints-only", "pass"),
                ("transport-does-not-grant-trust", "pass"),
            ],
            details: vec![
                crate::codec::record("node", vec![crate::codec::string(input.node)]),
                crate::codec::record("ticket", vec![crate::codec::string(&ticket)]),
                crate::codec::record("ticket-ref", vec![crate::codec::string(&ticket_ref)]),
                crate::codec::record("manifest-blob-ref", vec![crate::codec::string(&input.manifest_blob_ref)]),
                crate::codec::record("chunk-blob-refs", vec![crate::codec::sequence(
                    chunk_blob_refs.iter().map(crate::codec::string).collect(),
                )]),
            ],
        });
    crate::blocks::tree::registry::receipt(input.store_root, &receipt_value)?;
    debug_assert!(!ticket_ref.is_empty());
    debug_assert_eq!(chunk_blob_refs.len(), input.chunk_blobs.len());
    Ok(crate::blocks::ChunkIrohPublish {
        ticket,
        manifest_ref: input.manifest.manifest_ref,
        manifest_blob_ref: input.manifest_blob_ref,
        chunk_blob_refs,
        receipt_value,
    })
}

pub(super) fn manifest_refs(manifest: &crate::blocks::ChunkManifest) -> Vec<String> {
    manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect()
}

#[derive(Debug, Clone, Copy)]
pub struct IrohPublishRequest<'a> {
    pub manifest_ref: &'a str,
    pub node: &'a str,
}

pub fn publish_iroh_blobs(
    store_root: &std::path::Path,
    iroh_root: &std::path::Path,
    request: IrohPublishRequest<'_>,
) -> crate::failures::Result<crate::blocks::ChunkIrohPublish> {
    let store_root = crate::blocks::open_capability_chunk_root(store_root)?;
    let iroh_root = crate::blocks::open_capability_chunk_root(iroh_root)?;
    publish_iroh_blobs_with_roots(&store_root, &iroh_root, request)
}

pub fn publish_iroh_blobs_with_roots(
    store_root: &crate::blocks::CapabilityChunkRoot,
    iroh_root: &crate::blocks::CapabilityChunkRoot,
    request: IrohPublishRequest<'_>,
) -> crate::failures::Result<crate::blocks::ChunkIrohPublish> {
    crate::blocks::tree::layout::ensure_dirs(store_root)?;
    crate::blocks::tree::layout::ensure_iroh_dirs(iroh_root)?;
    let manifest = crate::blocks::tree::local::readout::read_admitted_manifest(
        store_root,
        crate::blocks::tree::local::readout::AdmittedManifestRead {
            operation: "iroh-publish",
            manifest_ref: request.manifest_ref,
        },
    )?;
    let chunk_refs = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    crate::blocks::tree::registry::deny_unsupported_transform(store_root, "iroh-publish", &manifest, &chunk_refs)?;

    let manifest_blob_ref = write_head(HeadInput {
        store_root,
        iroh_root,
        manifest: &manifest,
        chunk_refs: &chunk_refs,
    })?;

    let chunk_size_bytes =
        crate::blocks::tree::limits::chunk_size_to_usize(manifest.chunk_size_bytes, "manifest chunk size")?;
    let chunk_blobs = write_parts(PartsInput {
        store_root,
        iroh_root,
        manifest: &manifest,
        chunk_refs: &chunk_refs,
        chunk_size_bytes,
    })?;
    debug_assert_eq!(manifest_blob_ref, manifest.manifest_ref);
    debug_assert_eq!(chunk_blobs.len(), chunk_refs.len());

    finish_pass(FinishInput {
        store_root,
        iroh_root,
        node: request.node,
        manifest,
        manifest_blob_ref,
        chunk_blobs,
        chunk_refs: &chunk_refs,
    })
}
