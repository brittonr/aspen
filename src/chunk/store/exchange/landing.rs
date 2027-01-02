//! Iroh fetch completion: verified chunk blob copies into the destination root, index updates, and
//! the receipt.

struct BlobInput<'a> {
    iroh_root: &'a crate::blocks::CapabilityChunkRoot,
    dest_root: &'a crate::blocks::CapabilityChunkRoot,
    manifest: &'a crate::blocks::ChunkManifest,
    refs: &'a [String],
    blob: &'a crate::blocks::tree::exchange::token::IrohChunkBlob,
}

fn blob_bytes(input: BlobInput<'_>) -> crate::failures::Result<Vec<u8>> {
    let bytes: Vec<u8> =
        match crate::blocks::tree::exchange::token::read_iroh_blob(input.iroh_root, &input.blob.blob_ref) {
            Ok(bytes) => bytes,
            Err(error) => {
                let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
                    "iroh-fetch",
                    Some(&input.manifest.manifest_ref),
                    input.refs,
                    error.to_string(),
                    vec![("chunk-blob-availability", "fail"), ("deny-missing-chunk-blob", "pass")],
                );
                crate::blocks::tree::registry::receipt(input.dest_root, &receipt_value)?;
                return Err(error);
            }
        };
    if crate::blocks::tree::integrity::hash_blob_bytes(&bytes) == input.blob.blob_ref {
        debug_assert!(!input.blob.blob_ref.is_empty());
        debug_assert_eq!(crate::blocks::tree::integrity::hash_blob_bytes(&bytes), input.blob.blob_ref);
        return Ok(bytes);
    }
    let message = format!("Iroh chunk blob {} failed blob hash verification", input.blob.blob_ref);
    let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
        "iroh-fetch",
        Some(&input.manifest.manifest_ref),
        input.refs,
        &message,
        vec![("chunk-blob-verification", "fail"), ("deny-corrupt-chunk-blob", "pass")],
    );
    crate::blocks::tree::registry::receipt(input.dest_root, &receipt_value)?;
    Err(crate::failures::Failure::invalid_harness(message))
}

struct IncomingInput<'a> {
    iroh_root: &'a crate::blocks::CapabilityChunkRoot,
    dest_root: &'a crate::blocks::CapabilityChunkRoot,
    manifest: &'a crate::blocks::ChunkManifest,
    refs: &'a [String],
    parts: &'a std::collections::BTreeMap<String, crate::blocks::tree::exchange::token::IrohChunkBlob>,
    missing_before: &'a [String],
    part_size_bytes: usize,
}

fn record_corrupt_chunk_denial(
    input: &IncomingInput<'_>,
    error: &crate::failures::Failure,
) -> crate::failures::Result<()> {
    let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
        "iroh-fetch",
        Some(&input.manifest.manifest_ref),
        input.refs,
        error.to_string(),
        vec![
            ("streaming-chunk-verification", "fail"),
            ("deny-corrupt-chunk-blob", "pass"),
        ],
    );
    crate::blocks::tree::registry::receipt(input.dest_root, &receipt_value)
}

fn copy_incoming(input: IncomingInput<'_>) -> crate::failures::Result<Vec<String>> {
    let mut fetched_chunks = Vec::new();
    for part_ref in input.missing_before {
        let part = crate::blocks::tree::exchange::token::part_for(input.manifest, part_ref)?;
        let blob = crate::blocks::tree::exchange::token::blob_for(input.parts, part_ref)?;
        crate::blocks::tree::exchange::token::require_blob_len(
            input.dest_root,
            input.manifest,
            input.refs,
            part,
            blob,
        )?;
        let bytes = blob_bytes(BlobInput {
            iroh_root: input.iroh_root,
            dest_root: input.dest_root,
            manifest: input.manifest,
            refs: input.refs,
            blob,
        })?;
        if let Err(error) = crate::blocks::tree::integrity::verify_raw_chunk_bytes(
            &bytes,
            &part.chunk_ref,
            part.length_bytes,
            input.part_size_bytes,
        ) {
            record_corrupt_chunk_denial(&input, &error)?;
            return Err(error);
        }
        crate::blocks::tree::exchange::mirror::store_fetched_chunk(
            input.dest_root,
            part,
            &bytes,
            input.part_size_bytes,
        )?;
        crate::bounded::push(
            &mut fetched_chunks,
            part.chunk_ref.clone(),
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

struct FinishIncoming<'a> {
    dest_root: &'a crate::blocks::CapabilityChunkRoot,
    ticket_text: &'a str,
    peer: &'a str,
    manifest: crate::blocks::ChunkManifest,
    parsed_ticket: crate::blocks::tree::exchange::token::IrohChunkTicket,
    missing_before: Vec<String>,
    fetched_chunks: Vec<String>,
}

fn finish_incoming(input: FinishIncoming<'_>) -> crate::failures::Result<crate::blocks::ChunkIrohFetch> {
    crate::blocks::verify_manifest_with_root(input.dest_root, &input.manifest.manifest_ref)?;
    let receipt_value =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "iroh-fetch",
            decision: "pass",
            manifest_ref: Some(&input.manifest.manifest_ref),
            chunk_refs: &input.fetched_chunks,
            checks: vec![
                ("ticket-manifest-binding", "pass"),
                ("manifest-identity-preserved", "pass"),
                ("missing-chunk-calculation", "pass"),
                ("resumable-fetch", "pass"),
                ("streaming-chunk-verification", "pass"),
                ("transport-does-not-grant-trust", "pass"),
            ],
            details: vec![
                crate::codec::record("peer", vec![crate::codec::string(input.peer)]),
                crate::codec::record("ticket", vec![crate::codec::string(input.ticket_text)]),
                crate::codec::record("manifest-blob-ref", vec![crate::codec::string(
                    &input.parsed_ticket.manifest_blob_ref,
                )]),
                crate::codec::record("missing-before", vec![crate::codec::sequence(
                    input.missing_before.iter().map(crate::codec::string).collect(),
                )]),
                crate::codec::record("fetched", vec![crate::codec::sequence(
                    input.fetched_chunks.iter().map(crate::codec::string).collect(),
                )]),
            ],
        });
    let available_after = crate::blocks::tree::exchange::announce::manifest_refs(&input.manifest);
    crate::blocks::tree::registry::update::index_set_manifest_chunk_availability(
        input.dest_root,
        &input.manifest,
        &available_after,
        &[],
        Some(&receipt_value),
    )?;
    crate::blocks::tree::registry::update::index_set_partial_fetch(
        input.dest_root,
        crate::blocks::tree::registry::update::PartialFetchChange {
            manifest_ref: &input.manifest.manifest_ref,
            status: "complete",
            missing_before: &input.missing_before,
            fetched: &input.fetched_chunks,
        },
    )?;
    debug_assert_eq!(available_after.len(), input.manifest.chunks.len());
    debug_assert!(!input.manifest.manifest_ref.is_empty());
    Ok(crate::blocks::ChunkIrohFetch {
        ticket: input.ticket_text.to_string(),
        manifest_ref: input.manifest.manifest_ref,
        manifest_blob_ref: input.parsed_ticket.manifest_blob_ref,
        missing_before: input.missing_before,
        fetched_chunks: input.fetched_chunks,
        receipt_value,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct IrohFetchRequest<'a> {
    pub ticket: &'a str,
    pub expected_manifest_ref: Option<&'a str>,
    pub peer: &'a str,
}

pub fn fetch_iroh_blobs(
    iroh_root: &std::path::Path,
    dest_root: &std::path::Path,
    request: IrohFetchRequest<'_>,
) -> crate::failures::Result<crate::blocks::ChunkIrohFetch> {
    let iroh_root = crate::blocks::open_capability_chunk_root(iroh_root)?;
    let dest_root = crate::blocks::open_capability_chunk_root(dest_root)?;
    fetch_iroh_blobs_with_roots(&iroh_root, &dest_root, request)
}

pub fn fetch_iroh_blobs_with_roots(
    iroh_root: &crate::blocks::CapabilityChunkRoot,
    dest_root: &crate::blocks::CapabilityChunkRoot,
    request: IrohFetchRequest<'_>,
) -> crate::failures::Result<crate::blocks::ChunkIrohFetch> {
    crate::blocks::tree::layout::ensure_dirs(dest_root)?;
    crate::blocks::tree::layout::ensure_iroh_dirs(iroh_root)?;
    let advertised_manifest_ref = crate::blocks::tree::exchange::intake::claim_manifest(
        dest_root,
        request.ticket,
        request.expected_manifest_ref,
    )?;
    let parsed_ticket =
        crate::blocks::tree::exchange::intake::loaded_ticket(iroh_root, dest_root, &advertised_manifest_ref)?;
    let manifest = crate::blocks::tree::exchange::intake::received_manifest(iroh_root, dest_root, &parsed_ticket)?;
    let chunk_refs = crate::blocks::tree::exchange::announce::manifest_refs(&manifest);
    crate::blocks::tree::registry::deny_unsupported_transform(dest_root, "iroh-fetch", &manifest, &chunk_refs)?;

    let ticket_chunks = crate::blocks::tree::exchange::intake::ticket_parts(&parsed_ticket);
    let chunk_size_bytes =
        crate::blocks::tree::limits::chunk_size_to_usize(manifest.chunk_size_bytes, "manifest chunk size")?;
    let scan = crate::blocks::tree::exchange::intake::plan_incoming(
        dest_root,
        &manifest,
        &chunk_refs,
        &ticket_chunks,
        chunk_size_bytes,
    )?;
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

    let fetched_chunks = copy_incoming(IncomingInput {
        iroh_root,
        dest_root,
        manifest: &manifest,
        refs: &chunk_refs,
        parts: &ticket_chunks,
        missing_before: &scan.missing_before,
        part_size_bytes: chunk_size_bytes,
    })?;
    debug_assert_eq!(manifest.manifest_ref, advertised_manifest_ref);
    debug_assert_eq!(fetched_chunks.len(), scan.missing_before.len());

    finish_incoming(FinishIncoming {
        dest_root,
        ticket_text: request.ticket,
        peer: request.peer,
        manifest,
        parsed_ticket,
        missing_before: scan.missing_before,
        fetched_chunks,
    })
}
