//! The local Iroh ticket record and verified blob readback.

const CHUNK_IROH_TICKET_SCHEMA: &str = "molten.chunk-store.iroh-ticket.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IrohChunkBlob {
    pub(super) chunk_ref: String,
    pub(super) blob_ref: String,
    pub(super) length_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IrohChunkTicket {
    pub(super) manifest_ref: String,
    pub(super) manifest_blob_ref: String,
    pub(super) chunks: Vec<IrohChunkBlob>,
}

pub(super) struct IrohTicketHead<'a> {
    pub(super) manifest_ref: &'a str,
    pub(super) manifest_blob_ref: &'a str,
}

pub(super) fn iroh_ticket_value(head: IrohTicketHead<'_>, chunks: &[IrohChunkBlob]) -> preserves::IOValue {
    crate::codec::record("chunk-store-iroh-ticket-v1", vec![
        crate::codec::string(CHUNK_IROH_TICKET_SCHEMA),
        crate::codec::record("adapter", vec![crate::codec::string("iroh-local")]),
        crate::codec::record("manifest-ref", vec![crate::codec::string(head.manifest_ref)]),
        crate::codec::record("manifest-blob-ref", vec![crate::codec::string(head.manifest_blob_ref)]),
        crate::codec::record("chunks", vec![crate::codec::sequence(
            chunks
                .iter()
                .map(|chunk| {
                    crate::codec::record("chunk-blob", vec![
                        crate::codec::string(&chunk.chunk_ref),
                        crate::codec::string(&chunk.blob_ref),
                        crate::codec::u64_value(chunk.length_bytes),
                    ])
                })
                .collect(),
        )]),
    ])
}

pub(super) fn parse_iroh_ticket_value(value: &preserves::IOValue) -> crate::failures::Result<IrohChunkTicket> {
    let fields = crate::blocks::tree::wire::fields::simple_record(value, "chunk-store-iroh-ticket-v1", 5)?;
    crate::blocks::tree::wire::fields::require_schema(
        &fields[0],
        CHUNK_IROH_TICKET_SCHEMA,
        crate::codec::FieldLabel("chunk-store Iroh ticket"),
    )?;
    let adapter = crate::blocks::tree::wire::fields::record_string(&fields[1], "adapter")?;
    if adapter != "iroh-local" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported chunk-store Iroh adapter {adapter}"
        )));
    }
    let manifest_ref = crate::blocks::tree::wire::fields::record_string(&fields[2], "manifest-ref")?;
    crate::blocks::tree::layout::filename_for_ref(&manifest_ref)?;
    let manifest_blob_ref = crate::blocks::tree::wire::fields::record_string(&fields[3], "manifest-blob-ref")?;
    crate::blocks::tree::layout::filename_for_ref(&manifest_blob_ref)?;
    let chunk_values = crate::blocks::tree::wire::fields::record_sequence(&fields[4], "chunks")?;
    let mut chunks = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for chunk_value in &chunk_values {
        let chunk_blob = crate::blocks::tree::wire::fields::simple_record(chunk_value, "chunk-blob", 3)?;
        let chunk_ref = crate::blocks::tree::wire::fields::required_string(&chunk_blob[0], "chunk ref")?;
        let blob_ref = crate::blocks::tree::wire::fields::required_string(&chunk_blob[1], "blob ref")?;
        let length_bytes = crate::blocks::tree::wire::fields::required_u64(&chunk_blob[2], "chunk blob length")?;
        crate::blocks::tree::layout::filename_for_ref(&chunk_ref)?;
        crate::blocks::tree::layout::filename_for_ref(&blob_ref)?;
        if length_bytes == 0 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "Iroh chunk ticket maps {chunk_ref} to zero-length blob"
            )));
        }
        if !crate::blocks::tree::limits::insert_set_bounded(
            &mut seen,
            chunk_ref.clone(),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store Iroh ticket chunk set",
        )? {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "Iroh chunk ticket has duplicate chunk mapping for {chunk_ref}"
            )));
        }
        crate::bounded::push(
            &mut chunks,
            IrohChunkBlob {
                chunk_ref,
                blob_ref,
                length_bytes,
            },
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store Iroh ticket chunks",
        )?;
    }
    debug_assert_eq!(adapter, "iroh-local");
    debug_assert_eq!(chunks.len(), seen.len());
    Ok(IrohChunkTicket {
        manifest_ref,
        manifest_blob_ref,
        chunks,
    })
}

pub(super) fn read_iroh_ticket(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
) -> crate::failures::Result<preserves::IOValue> {
    let bytes = root.root().read(&crate::blocks::tree::layout::iroh_ticket_path(manifest_ref)?)?;
    crate::codec::parse_canonical_bytes(&bytes)
}

pub(super) fn read_iroh_blob(
    root: &crate::blocks::CapabilityChunkRoot,
    blob_ref: &str,
) -> crate::failures::Result<Vec<u8>> {
    let bytes = root.root().read(&crate::blocks::tree::layout::iroh_blob_path(blob_ref)?)?;
    let actual_ref = crate::blocks::tree::integrity::hash_blob_bytes(&bytes);
    if actual_ref != blob_ref {
        return Err(crate::failures::Failure::invalid_harness(format!("Iroh blob {blob_ref} hashes to {actual_ref}")));
    }
    Ok(bytes)
}

pub(super) fn part_for<'a>(
    manifest: &'a crate::blocks::ChunkManifest,
    part_ref: &str,
) -> crate::failures::Result<&'a crate::blocks::ChunkRef> {
    manifest
        .chunks
        .iter()
        .find(|candidate| candidate.chunk_ref == part_ref)
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("manifest missing expected chunk {part_ref}")))
}

pub(super) fn blob_for<'a>(
    parts: &'a std::collections::BTreeMap<String, IrohChunkBlob>,
    part_ref: &str,
) -> crate::failures::Result<&'a IrohChunkBlob> {
    parts.get(part_ref).ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!("Iroh ticket lacks blob mapping for chunk {part_ref}"))
    })
}

pub(super) fn require_blob_len(
    dest_root: &crate::blocks::CapabilityChunkRoot,
    manifest: &crate::blocks::ChunkManifest,
    refs: &[String],
    part: &crate::blocks::ChunkRef,
    blob: &IrohChunkBlob,
) -> crate::failures::Result<()> {
    if blob.length_bytes == part.length_bytes {
        return Ok(());
    }
    let message = format!(
        "Iroh ticket length {} for chunk {} does not match manifest length {}",
        blob.length_bytes, part.chunk_ref, part.length_bytes
    );
    let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
        "iroh-fetch",
        Some(&manifest.manifest_ref),
        refs,
        &message,
        vec![("ticket-chunk-map", "fail"), ("deny-incomplete-ticket", "pass")],
    );
    crate::blocks::tree::registry::receipt(dest_root, &receipt_value)?;
    Err(crate::failures::Failure::invalid_harness(message))
}
