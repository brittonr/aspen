//! Byte-range reads that verify only the chunks a range touches.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkByteRange {
    pub offset_bytes: u64,
    pub length_bytes: u64,
}

struct SpanInput<'a> {
    root: &'a crate::blocks::CapabilityChunkRoot,
    manifest: &'a crate::blocks::ChunkManifest,
    refs: &'a [String],
    range: ChunkByteRange,
}

struct SpanWindow {
    chunk_size_bytes: usize,
    offset_bytes: usize,
    end: usize,
    first: usize,
    last_exclusive: usize,
    expected_len: usize,
}

struct SpanData {
    bytes: Vec<u8>,
    refs: Vec<String>,
}

fn span_window(manifest: &crate::blocks::ChunkManifest, range: ChunkByteRange) -> crate::failures::Result<SpanWindow> {
    let chunk_size_bytes = usize::try_from(manifest.chunk_size_bytes).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!(
            "manifest chunk size is unsupported on this platform: {error}"
        ))
    })?;
    if chunk_size_bytes == 0 {
        return Err(crate::failures::Failure::invalid_harness("manifest chunk size must be greater than zero"));
    }
    let offset_idx_bytes = usize::try_from(range.offset_bytes).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("range offset is unsupported on this platform: {error}"))
    })?;
    let length_idx_bytes = usize::try_from(range.length_bytes).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("range length is unsupported on this platform: {error}"))
    })?;
    crate::bounded::ensure_count_at_most(
        crate::bounded::CountBound {
            count: length_idx_bytes,
            maximum: crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES,
        },
        "chunk store range bytes",
    )?;
    let end = range
        .offset_bytes
        .checked_add(range.length_bytes)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("range offset and length overflow"))?;
    let end_usize = usize::try_from(end).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("range end is unsupported on this platform: {error}"))
    })?;
    let first = offset_idx_bytes
        .checked_div(chunk_size_bytes)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("range chunk size must be non-zero"))?;
    debug_assert!(chunk_size_bytes > 0);
    debug_assert!(end_usize >= offset_idx_bytes);
    Ok(SpanWindow {
        chunk_size_bytes,
        offset_bytes: offset_idx_bytes,
        end: end_usize,
        first,
        last_exclusive: end_usize.div_ceil(chunk_size_bytes),
        expected_len: length_idx_bytes,
    })
}

fn record_range_chunk_denial(input: &SpanInput<'_>, error: &crate::failures::Failure) -> crate::failures::Result<()> {
    let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
        "range-read",
        Some(&input.manifest.manifest_ref),
        input.refs,
        error.to_string(),
        vec![
            ("range-chunk-verification", "fail"),
            ("deny-corrupt-or-missing-chunk", "pass"),
        ],
    );
    crate::blocks::tree::registry::receipt(input.root, &receipt_value)
}

fn read_span(input: SpanInput<'_>) -> crate::failures::Result<SpanData> {
    let mut bytes = Vec::new();
    let mut refs = Vec::new();
    let mut expected_len = 0usize;
    if input.range.length_bytes > 0 {
        let window = span_window(input.manifest, input.range)?;
        expected_len = window.expected_len;
        for index in window.first..window.last_exclusive {
            let chunk = input.manifest.chunks.get(index).ok_or_else(|| {
                crate::failures::Failure::invalid_harness(format!("range maps to missing chunk index {index}"))
            })?;
            let chunk_bytes = match crate::blocks::read_verified_chunk(input.root, chunk, window.chunk_size_bytes) {
                Ok(bytes) => bytes,
                Err(error) => {
                    record_range_chunk_denial(&input, &error)?;
                    return Err(error);
                }
            };
            let chunk_start = index.saturating_mul(window.chunk_size_bytes);
            let wanted_start = window.offset_bytes.saturating_sub(chunk_start);
            let wanted_end = window.end.saturating_sub(chunk_start).min(chunk_bytes.len());
            crate::blocks::tree::limits::extend_bytes_bounded(
                &mut bytes,
                &chunk_bytes[wanted_start..wanted_end],
                crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES,
                "chunk store range bytes",
            )?;
            crate::bounded::push(
                &mut refs,
                chunk.chunk_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                "chunk store range touched chunks",
            )?;
        }
    }
    if bytes.len() != expected_len {
        let message =
            format!("range reconstruction length mismatch: got {}, expected {}", bytes.len(), input.range.length_bytes);
        let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
            "range-read",
            Some(&input.manifest.manifest_ref),
            input.refs,
            &message,
            vec![
                ("range-chunk-verification", "fail"),
                ("deny-range-reconstruction-mismatch", "pass"),
            ],
        );
        crate::blocks::tree::registry::receipt(input.root, &receipt_value)?;
        return Err(crate::failures::Failure::invalid_harness(message));
    }
    debug_assert_eq!(bytes.len(), expected_len);
    debug_assert!(refs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    Ok(SpanData { bytes, refs })
}

pub fn range_read(
    root: &std::path::Path,
    manifest_ref: &str,
    range: ChunkByteRange,
) -> crate::failures::Result<crate::blocks::ChunkRangeRead> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    range_read_with_root(&root, manifest_ref, range)
}

pub fn range_read_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
    range: ChunkByteRange,
) -> crate::failures::Result<crate::blocks::ChunkRangeRead> {
    let manifest = crate::blocks::tree::local::readout::read_admitted_manifest(
        root,
        crate::blocks::tree::local::readout::AdmittedManifestRead {
            operation: "range-read",
            manifest_ref,
        },
    )?;
    let chunk_refs = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect::<Vec<_>>();
    let end = range.offset_bytes.saturating_add(range.length_bytes);
    if range.offset_bytes > manifest.total_len || end > manifest.total_len {
        let message = format!("range {}..{end} outside object length {}", range.offset_bytes, manifest.total_len);
        let receipt_value = crate::blocks::tree::wire::outcome::denial_receipt_value(
            "range-read",
            Some(&manifest.manifest_ref),
            &chunk_refs,
            &message,
            vec![("range-bounds", "fail"), ("deny-out-of-bounds-range", "pass")],
        );
        crate::blocks::tree::registry::receipt(root, &receipt_value)?;
        return Err(crate::failures::Failure::invalid_harness(message));
    }
    crate::blocks::tree::registry::deny_unsupported_transform(root, "range-read", &manifest, &chunk_refs)?;
    let span = read_span(SpanInput {
        root,
        manifest: &manifest,
        refs: &chunk_refs,
        range,
    })?;
    let receipt_value =
        crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "range-read",
            decision: "pass",
            manifest_ref: Some(&manifest.manifest_ref),
            chunk_refs: &span.refs,
            checks: vec![
                ("range-bounds", "pass"),
                ("chunk-order-root", "pass"),
                ("range-chunk-verification", "pass"),
                ("redb-index-availability", "pass"),
            ],
            details: vec![
                crate::codec::record("offset", vec![crate::codec::u64_value(range.offset_bytes)]),
                crate::codec::record("length", vec![crate::codec::u64_value(range.length_bytes)]),
            ],
        });
    crate::blocks::tree::registry::update::index_manifest_available(root, &manifest, &receipt_value)?;
    debug_assert!(end <= manifest.total_len);
    debug_assert!(u64::try_from(span.bytes.len()).is_ok_and(|len| len == range.length_bytes));
    Ok(crate::blocks::ChunkRangeRead {
        manifest_ref: manifest.manifest_ref,
        offset_bytes: range.offset_bytes,
        length_bytes: range.length_bytes,
        bytes: span.bytes,
        receipt_value,
    })
}
