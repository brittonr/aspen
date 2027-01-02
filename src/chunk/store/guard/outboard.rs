//! Remote byte-source hints and range readback verified before any byte is exposed.

const REMOTE_BYTE_SOURCE_HINT_SCHEMA: &str = "molten.chunk-store.remote-byte-source-hint.v1";
const REMOTE_BYTE_SOURCE_READBACK_SCHEMA: &str = "molten.chunk-store.remote-byte-source-readback-receipt.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteByteSourceHintInput<'a> {
    pub manifest_ref: &'a str,
    pub location: &'a str,
    pub outboard_ref: &'a str,
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteByteSourceHint {
    pub hint_ref: String,
    pub manifest_ref: String,
    pub location: String,
    pub outboard_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRangeReadbackInput<'a> {
    pub hint: &'a RemoteByteSourceHint,
    pub manifest: &'a crate::blocks::ChunkManifest,
    pub offset_bytes: u64,
    pub length_bytes: u64,
    pub chunk_bytes: &'a [(String, Vec<u8>)],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRangeReadbackReceipt {
    pub decision: String,
    pub bytes: Vec<u8>,
    pub diagnostics: Vec<String>,
    pub receipt_value: preserves::IOValue,
}

pub fn remote_byte_source_hint(input: &RemoteByteSourceHintInput<'_>) -> crate::failures::Result<RemoteByteSourceHint> {
    crate::codec::validate_content_ref(input.manifest_ref)?;
    crate::codec::validate_content_ref(input.outboard_ref)?;
    crate::blocks::tree::planner::validate_chunk_refs(input.evidence_refs, "remote byte source evidence ref")?;
    validate_remote_location(input.location)?;
    let value = crate::codec::record("remote-byte-source-hint-v1", vec![
        crate::codec::string(REMOTE_BYTE_SOURCE_HINT_SCHEMA),
        crate::codec::record("manifest", vec![crate::codec::string(input.manifest_ref)]),
        crate::codec::record("location", vec![crate::codec::string(input.location)]),
        crate::codec::record("outboard", vec![crate::codec::string(input.outboard_ref)]),
        crate::codec::record("evidence", vec![crate::blocks::tree::wire::encode::string_sequence(input.evidence_refs)]),
        crate::codec::record("caveat", vec![crate::codec::string(
            "remote byte-source hints are locations, not object identity or mutation authority",
        )]),
    ]);
    let hint_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!hint_ref.is_empty());
    debug_assert!(!input.location.is_empty());
    Ok(RemoteByteSourceHint {
        hint_ref,
        manifest_ref: input.manifest_ref.to_string(),
        location: input.location.to_string(),
        outboard_ref: input.outboard_ref.to_string(),
        value,
    })
}

pub fn verify_remote_range_readback(
    input: &RemoteRangeReadbackInput<'_>,
) -> crate::failures::Result<RemoteRangeReadbackReceipt> {
    crate::blocks::tree::planner::validate_chunk_manifest_identity(input.manifest)?;
    crate::bounded::ensure_count_at_most(
        crate::bounded::CountBound {
            count: input.chunk_bytes.len(),
            maximum: crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
        },
        "remote byte-source supplied chunks",
    )?;
    let mut diagnostics = Vec::with_capacity(crate::blocks::tree::planner::CHUNK_SYNC_DIAGNOSTIC_CAPACITY);
    if input.hint.manifest_ref != input.manifest.manifest_ref {
        diagnostics.push("remote byte-source hint manifest does not match requested manifest".to_string());
    }
    let required_chunks = required_chunks_for_remote_range(
        input.manifest,
        crate::blocks::ChunkByteRange {
            offset_bytes: input.offset_bytes,
            length_bytes: input.length_bytes,
        },
        &mut diagnostics,
    )?;
    let mut bytes = verified_range_bytes(input, &required_chunks, &mut diagnostics)?;
    if !diagnostics.is_empty() {
        bytes.clear();
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    debug_assert!(diagnostics.is_empty() || bytes.is_empty());
    debug_assert!(input.chunk_bytes.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    let receipt_value = readback_receipt(input, decision, &required_chunks, &diagnostics);
    Ok(RemoteRangeReadbackReceipt {
        decision: decision.to_string(),
        bytes,
        diagnostics,
        receipt_value,
    })
}

/// Concatenates the supplied bytes of every required chunk whose content ref verifies; each
/// mismatch or missing chunk becomes a diagnostic instead.
fn verified_range_bytes(
    input: &RemoteRangeReadbackInput<'_>,
    required_chunks: &[String],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<Vec<u8>> {
    let supplied = input
        .chunk_bytes
        .iter()
        .map(|(reference, chunk_bytes)| (reference.as_str(), chunk_bytes.as_slice()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut bytes = Vec::new();
    for chunk_ref in required_chunks {
        match supplied.get(chunk_ref.as_str()) {
            Some(chunk_bytes) => {
                crate::bounded::ensure_count_at_most(
                    crate::bounded::CountBound {
                        count: chunk_bytes.len(),
                        maximum: crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES,
                    },
                    "remote byte-source chunk bytes",
                )?;
                let chunk_size_bytes = usize::try_from(input.manifest.chunk_size_bytes).map_err(|error| {
                    crate::failures::Failure::invalid_harness(format!(
                        "remote byte-source chunk size cannot fit usize: {error}"
                    ))
                })?;
                let actual_ref = crate::blocks::hash_chunk(chunk_bytes, chunk_size_bytes);
                if actual_ref != *chunk_ref {
                    diagnostics.push_item(format!("remote byte-source chunk {chunk_ref} verified as {actual_ref}"));
                } else {
                    crate::blocks::tree::limits::extend_bytes_bounded(
                        &mut bytes,
                        chunk_bytes,
                        crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES,
                        "remote byte-source readback bytes",
                    )?;
                }
            }
            None => diagnostics.push_item(format!("remote byte-source missing required chunk {chunk_ref}")),
        }
    }
    debug_assert!(bytes.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES);
    debug_assert!(supplied.len() <= input.chunk_bytes.len());
    Ok(bytes)
}

fn readback_receipt(
    input: &RemoteRangeReadbackInput<'_>,
    decision: &str,
    required_chunks: &[String],
    diagnostics: &[String],
) -> preserves::IOValue {
    crate::codec::record("remote-byte-source-readback-receipt-v1", vec![
        crate::codec::string(REMOTE_BYTE_SOURCE_READBACK_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(decision)]),
        crate::codec::record("hint", vec![crate::codec::string(&input.hint.hint_ref)]),
        crate::codec::record("manifest", vec![crate::codec::string(&input.manifest.manifest_ref)]),
        crate::codec::record("offset", vec![crate::codec::string(input.offset_bytes.to_string())]),
        crate::codec::record("length", vec![crate::codec::string(input.length_bytes.to_string())]),
        crate::codec::record("required-chunks", vec![crate::blocks::tree::wire::encode::string_sequence(
            required_chunks,
        )]),
        crate::codec::record("diagnostics", vec![crate::blocks::tree::wire::encode::string_sequence(diagnostics)]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::blocks::tree::wire::encode::check_record(crate::blocks::tree::wire::encode::CheckEntry {
                name: "source-hint-not-identity",
                status: "pass",
            }),
            crate::blocks::tree::wire::encode::check_record(crate::blocks::tree::wire::encode::CheckEntry {
                name: "range-verified-before-exposure",
                status: if diagnostics.is_empty() { "pass" } else { "fail" },
            }),
        ])]),
    ])
}

fn validate_remote_location(location: &str) -> crate::failures::Result<()> {
    const ALLOWED_SCHEMES: [&str; 4] = ["s3://", "http://", "https://", "iroh://"];
    if ALLOWED_SCHEMES.iter().any(|scheme| location.starts_with(scheme)) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported remote byte-source location {location}"
        )))
    }
}

struct ByteSpan {
    start: u64,
    end: u64,
}

fn required_chunks_for_remote_range(
    manifest: &crate::blocks::ChunkManifest,
    range: crate::blocks::ChunkByteRange,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<Vec<String>> {
    let end = range
        .offset_bytes
        .checked_add(range.length_bytes)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("remote byte-source range end overflow"))?;
    if end > manifest.total_len {
        diagnostics.push_item("remote byte-source range exceeds manifest length".to_string());
    }
    let mut refs = Vec::with_capacity(manifest.chunks.len());
    let mut chunk_start = 0_u64;
    for chunk in &manifest.chunks {
        let chunk_end = chunk_start
            .checked_add(chunk.length_bytes)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("remote byte-source chunk range overflow"))?;
        if ranges_overlap(
            ByteSpan {
                start: range.offset_bytes,
                end,
            },
            ByteSpan {
                start: chunk_start,
                end: chunk_end,
            },
        ) {
            refs.push(chunk.chunk_ref.clone());
        }
        chunk_start = chunk_end;
    }
    debug_assert!(refs.len() <= manifest.chunks.len());
    debug_assert!(end >= range.offset_bytes);
    Ok(refs)
}

const fn ranges_overlap(left: ByteSpan, right: ByteSpan) -> bool {
    left.start < right.end && right.start < left.end
}
