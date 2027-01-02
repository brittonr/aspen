//! Chunk writes with dedup verification, the manifest record, and the put receipts.

pub(super) struct Written {
    values: Vec<preserves::IOValue>,
    refs: Vec<crate::blocks::ChunkRef>,
    dedup_refs: Vec<String>,
    dedup_hits: usize,
}

pub(super) struct FinalizeInput<'a> {
    pub(super) root: &'a crate::blocks::CapabilityChunkRoot,
    pub(super) object_kind: &'a str,
    pub(super) total_len: u64,
    pub(super) chunk_size_input_bytes: u64,
    pub(super) chunk_size_bytes: usize,
    pub(super) transforms: &'a crate::blocks::ChunkTransforms,
    pub(super) metadata_ref: &'a str,
    pub(super) policy_refs: &'a [String],
    pub(super) written: Written,
}

/// Stores one put chunk and reports whether it was a dedup hit. A torn chunk is repaired and is not
/// a dedup hit; an existing chunk that is not a regular file or fails verification is denied with a
/// `dedup-hit` receipt.
fn ensure_part(
    root: &crate::blocks::CapabilityChunkRoot,
    chunk: &[u8],
    chunk_size_bytes: usize,
) -> crate::failures::Result<(String, bool)> {
    let chunk_ref = crate::blocks::hash_chunk(chunk, chunk_size_bytes);
    let path = crate::blocks::tree::layout::chunk_path(&chunk_ref)?;
    if let Some(kind) = root.root().entry_kind_optional(&path)?
        && kind != crate::local_store::MemberKind::File
    {
        let error = crate::failures::Failure::invalid_harness(format!(
            "chunk store content path for {chunk_ref} must be a regular file, got {kind:?}"
        ));
        record_dedup_denial(root, &chunk_ref, &error)?;
        return Err(error);
    }
    let write = crate::blocks::tree::layout::ImmutableWrite {
        root,
        receipt_root: root,
        path: &path,
        bytes: chunk,
        expected_ref: &chunk_ref,
    };
    let member = crate::blocks::tree::layout::store_member(&write, |existing| {
        let verified = crate::blocks::tree::integrity::verify_existing_chunk(
            existing,
            &chunk_ref,
            chunk.len() as u64,
            chunk_size_bytes,
        );
        if let Err(error) = &verified {
            record_dedup_denial(root, &chunk_ref, error)?;
        }
        verified
    })?;
    debug_assert!(!chunk_ref.is_empty());
    debug_assert!(chunk.len() <= chunk_size_bytes);
    Ok((chunk_ref, member == crate::local_store::ContentMember::Existing))
}

fn record_dedup_denial(
    root: &crate::blocks::CapabilityChunkRoot,
    chunk_ref: &str,
    error: &crate::failures::Failure,
) -> crate::failures::Result<()> {
    let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
        "dedup-hit",
        None,
        &[chunk_ref.to_string()],
        error.to_string(),
        vec![
            ("existing-chunk-hash-binding", "fail"),
            ("deny-corrupt-dedup-source", "pass"),
        ],
    );
    crate::blocks::tree::registry::receipt(root, &receipt_value)
}

pub(super) fn write_put_parts(
    root: &crate::blocks::CapabilityChunkRoot,
    bytes: &[u8],
    chunk_size_bytes: usize,
    transforms: &crate::blocks::ChunkTransforms,
) -> crate::failures::Result<Written> {
    let mut values = Vec::new();
    let mut refs = Vec::new();
    let mut dedup_refs = Vec::new();
    let mut dedup_hits = 0usize;
    let chunker = crate::blocks::FIXED_V1_CHUNKER.to_string();
    for chunk in bytes.chunks(chunk_size_bytes) {
        let (chunk_ref, was_present) = ensure_part(root, chunk, chunk_size_bytes)?;
        if was_present {
            dedup_hits = dedup_hits.saturating_add(1);
            crate::bounded::push(
                &mut dedup_refs,
                chunk_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                "chunk store dedup chunks",
            )?;
        }
        crate::bounded::push(
            &mut refs,
            crate::blocks::ChunkRef {
                chunk_ref: chunk_ref.clone(),
                length_bytes: chunk.len() as u64,
                domain: crate::blocks::tree::integrity::chunk_domain(chunk_size_bytes),
                chunker: chunker.clone(),
                transforms: transforms.clone(),
            },
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store chunk refs",
        )?;
        crate::bounded::push(
            &mut values,
            crate::blocks::tree::wire::encode::chunk_ref_value(
                &chunk_ref,
                chunk.len() as u64,
                chunk_size_bytes,
                transforms,
            ),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store chunk values",
        )?;
    }
    debug_assert_eq!(values.len(), refs.len());
    debug_assert_eq!(dedup_refs.len(), dedup_hits);
    Ok(Written {
        values,
        refs,
        dedup_refs,
        dedup_hits,
    })
}

fn note_reuse(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
    refs: &[String],
) -> crate::failures::Result<()> {
    if refs.is_empty() {
        return Ok(());
    }
    let dedup_receipt =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "dedup-hit",
            decision: "pass",
            manifest_ref: Some(manifest_ref),
            chunk_refs: refs,
            checks: vec![
                ("existing-chunk-hash-binding", "pass"),
                ("dedup-no-rewrite", "pass"),
                ("receipt-index-update", "pass"),
            ],
            details: vec![crate::codec::record("dedup-hits", vec![crate::codec::u64_value(
                refs.len() as u64,
            )])],
        });
    debug_assert!(!refs.is_empty());
    debug_assert!(!manifest_ref.is_empty());
    crate::blocks::tree::registry::receipt(root, &dedup_receipt)
}

pub(super) fn finish_put(input: FinalizeInput<'_>) -> crate::failures::Result<crate::blocks::ChunkPut> {
    let Written {
        values,
        refs,
        dedup_refs,
        dedup_hits,
    } = input.written;
    let root_ref = crate::blocks::tree::wire::encode::chunk_root_ref(&refs)?;
    let manifest_value = crate::blocks::tree::wire::encode::manifest_value(
        &crate::blocks::tree::wire::encode::ChunkManifestValueInput {
            object_kind: input.object_kind,
            total_len: input.total_len,
            chunk_size_bytes: input.chunk_size_input_bytes,
            transforms: input.transforms,
            metadata_ref: input.metadata_ref,
            policy_refs: input.policy_refs,
            chunks: &values,
            root_ref: &root_ref,
            evidence_refs: &[],
        },
    );
    let manifest_ref = crate::codec::canonical_hash(&manifest_value)?;
    crate::blocks::tree::layout::write_immutable_bytes(
        &crate::blocks::tree::layout::ImmutableWrite {
            root: input.root,
            receipt_root: input.root,
            path: &crate::blocks::tree::layout::manifest_path(&manifest_ref)?,
            bytes: &crate::codec::canonical_bytes(&manifest_value)?,
            expected_ref: &manifest_ref,
        },
        crate::codec::parse_canonical_bytes,
    )?;
    let receipt_chunk_refs = refs.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    let receipt_value =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "manifest-create",
            decision: "pass",
            manifest_ref: Some(&manifest_ref),
            chunk_refs: &receipt_chunk_refs,
            checks: vec![
                ("fixed-v1-chunking", "pass"),
                ("chunk-hash-binding", "pass"),
                ("manifest-root-binding", "pass"),
                ("immutable-chunk-store", "pass"),
                ("confidentiality-policy-admission", "pass"),
                ("transform-ordering", "pass"),
                ("protected-commitment-binding", "pass"),
                ("redb-index-update", "pass"),
            ],
            details: vec![
                crate::codec::record("object-kind", vec![crate::codec::string(input.object_kind)]),
                crate::codec::record("total-len", vec![crate::codec::u64_value(input.total_len)]),
                crate::codec::record("chunk-size", vec![crate::codec::u64_value(input.chunk_size_bytes as u64)]),
                crate::codec::record("dedup-hits", vec![crate::codec::u64_value(dedup_hits as u64)]),
            ],
        });
    crate::blocks::tree::registry::update::index_put(input.root, &manifest_value, &refs, &receipt_value)?;
    note_reuse(input.root, &manifest_ref, &dedup_refs)?;
    debug_assert!(!manifest_ref.is_empty());
    debug_assert_eq!(values.len(), refs.len());
    Ok(crate::blocks::ChunkPut {
        manifest_ref,
        object_kind: input.object_kind.to_string(),
        total_len: input.total_len,
        chunk_refs: refs.into_iter().map(|chunk| chunk.chunk_ref).collect(),
        dedup_hits,
        manifest_value,
        receipt_value,
    })
}
