use super::*;

pub fn decide_index(input: &IndexInput) -> Result<IndexDecision> {
    let mut diagnostics = Vec::new();
    collect_ref_diagnostics(std::slice::from_ref(&input.bundle_ref), "bundle", &mut diagnostics)?;
    collect_ref_diagnostics(std::slice::from_ref(&input.requester_ref), "requester", &mut diagnostics)?;
    collect_visibility_diagnostics(&input.visibility, &mut diagnostics)?;
    validate_count(input.members.len(), CountBound(MAX_MEMBERS), "gateway index member")?;
    debug_assert!(input.members.len() <= MAX_MEMBERS);
    let hidden = input.visibility.hidden_refs.iter().collect::<Set<_>>();
    let entry_cap = input.members.len().min(MAX_MEMBERS);
    let redacted_name = "redacted".to_string();
    let mut entries = Vec::with_capacity(entry_cap);
    for member in &input.members {
        validate_member(member, &mut diagnostics)?;
        if !member.visible || hidden.contains(&member.object_ref) {
            push_diagnostic(&mut diagnostics, "hidden member omitted without leaking ref")?;
            continue;
        }
        let should_redact = member.sensitive
            && (input.visibility.profile == PUBLIC_PROFILE || input.visibility.profile == DIAGNOSTIC_PROFILE)
            && !input.visibility.allow_sensitive_names;
        entries.push(if should_redact {
            IndexEntry {
                name: redacted_name.clone(),
                object_ref: None,
                size: None,
                mime_hint: None,
                redacted: true,
            }
        } else {
            IndexEntry {
                name: member.name.clone(),
                object_ref: Some(member.object_ref.clone()),
                size: Some(member.size_bytes),
                mime_hint: member.mime_hint.clone(),
                redacted: false,
            }
        });
    }
    let decision = if diagnostics.iter().any(|diagnostic| diagnostic.contains("invalid")) {
        "deny"
    } else {
        "pass"
    }
    .to_string();
    debug_assert!(entries.len() <= input.members.len());
    let receipt_value = index_receipt_value(IndexReceiptInput {
        decision: &decision,
        bundle_ref: &input.bundle_ref,
        requester_ref: &input.requester_ref,
        visibility: &input.visibility,
        entries: &entries,
        diagnostics: &diagnostics,
    })?;
    Ok(IndexDecision {
        decision,
        bundle_ref: input.bundle_ref.clone(),
        entries,
        diagnostics,
        receipt_value,
    })
}

pub fn receipt_authorizes_mutation(_receipt: &IoValue) -> bool {
    false
}

pub(super) fn normalize_range(
    manifest: Option<&ChunkManifest>,
    requested: Option<Range>,
    diagnostics: &mut impl DiagnosticSink,
) -> Result<Option<Range>> {
    let Some(manifest) = manifest else {
        if requested.is_some() {
            push_diagnostic(diagnostics, "range request requires a chunk manifest before lookup")?;
        }
        return Ok(None);
    };
    let total_len = manifest.total_len;
    let range = requested.unwrap_or(Range {
        offset_bytes: RANGE_START,
        length_bytes: total_len,
    });
    let Some(end) = range.offset_bytes.checked_add(range.length_bytes) else {
        push_diagnostic(diagnostics, "range offset and length overflow")?;
        return Ok(Some(range));
    };
    debug_assert!(end >= range.offset_bytes);
    debug_assert_eq!(end.saturating_sub(range.offset_bytes), range.length_bytes);
    if range.offset_bytes > total_len || end > total_len {
        push_diagnostic(diagnostics, "range outside object length")?;
    }
    Ok(Some(range))
}

pub(super) fn required_chunks_for_range(
    manifest: &ChunkManifest,
    range: Range,
    diagnostics: &mut impl DiagnosticSink,
) -> Result<Vec<String>> {
    if range.length_bytes == EMPTY_RANGE_LENGTH {
        return Ok(Vec::new());
    }
    let chunk_size_bytes = usize::try_from(manifest.chunk_size_bytes)
        .map_err(|error| Failure::invalid_harness(format!("gateway chunk size unsupported: {error}")))?;
    if chunk_size_bytes < MIN_CHUNK_SIZE {
        push_diagnostic(diagnostics, "manifest chunk size must be non-zero")?;
        return Ok(Vec::new());
    }
    let offset_bytes = usize::try_from(range.offset_bytes)
        .map_err(|error| Failure::invalid_harness(format!("gateway range offset unsupported: {error}")))?;
    let end = usize::try_from(range.offset_bytes.saturating_add(range.length_bytes))
        .map_err(|error| Failure::invalid_harness(format!("gateway range end unsupported: {error}")))?;
    let first = offset_bytes
        .checked_div(chunk_size_bytes)
        .ok_or_else(|| Failure::invalid_harness("gateway chunk size must be non-zero"))?;
    debug_assert!(chunk_size_bytes > 0);
    let last_exclusive = end.div_ceil(chunk_size_bytes);
    let chunk_count = last_exclusive.saturating_sub(first);
    debug_assert!(chunk_size_bytes >= MIN_CHUNK_SIZE);
    let mut refs = Vec::with_capacity(chunk_count);
    for index in first..last_exclusive {
        let Some(chunk) = manifest.chunks.get(index) else {
            push_diagnostic(diagnostics, "range maps to missing manifest chunk")?;
            continue;
        };
        refs.push(chunk.chunk_ref.clone());
    }
    debug_assert!(refs.len() <= chunk_count);
    Ok(refs)
}

pub(super) fn reconstruct_verified_range(
    manifest: &ChunkManifest,
    range: Range,
    chunks: &Map<String, Vec<u8>>,
    chunk_size_bytes: usize,
    diagnostics: &mut impl DiagnosticSink,
) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    let offset_bytes = usize::try_from(range.offset_bytes)
        .map_err(|error| Failure::invalid_harness(format!("gateway range offset unsupported: {error}")))?;
    let end = usize::try_from(range.offset_bytes.saturating_add(range.length_bytes))
        .map_err(|error| Failure::invalid_harness(format!("gateway range end unsupported: {error}")))?;
    if range.length_bytes == EMPTY_RANGE_LENGTH {
        return Ok(output);
    }
    let first = offset_bytes
        .checked_div(chunk_size_bytes)
        .ok_or_else(|| Failure::invalid_harness("gateway chunk size must be non-zero"))?;
    debug_assert!(chunk_size_bytes > 0);
    let last_exclusive = end.div_ceil(chunk_size_bytes);
    for index in first..last_exclusive {
        let Some(chunk) = manifest.chunks.get(index) else {
            push_diagnostic(diagnostics, "range maps to missing manifest chunk")?;
            continue;
        };
        let Some(bytes) = chunks.get(&chunk.chunk_ref) else {
            push_diagnostic(diagnostics, "missing chunk denies before response")?;
            continue;
        };
        let actual_ref = hash_fixed_chunk(bytes, chunk_size_bytes);
        if actual_ref != chunk.chunk_ref {
            push_diagnostic(diagnostics, "corrupt chunk denies before response")?;
            continue;
        }
        if bytes.len() as u64 != chunk.length_bytes {
            push_diagnostic(diagnostics, "wrong chunk length denies before response")?;
            continue;
        }
        let chunk_start = index.saturating_mul(chunk_size_bytes);
        let wanted_start = offset_bytes.saturating_sub(chunk_start);
        let wanted_end = end.saturating_sub(chunk_start).min(bytes.len());
        output.extend_from_slice(&bytes[wanted_start..wanted_end]);
        if output.len() > MAX_CHUNK_BYTES {
            push_diagnostic(diagnostics, "gateway reconstructed bytes exceed bound")?;
            return Ok(Vec::new());
        }
    }
    if output.len() as u64 != range.length_bytes {
        push_diagnostic(diagnostics, "range reconstruction length mismatch")?;
    }
    debug_assert!(output.len() <= MAX_CHUNK_BYTES);
    Ok(output)
}

pub(super) fn hash_fixed_chunk(bytes: &[u8], chunk_size_bytes: usize) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"molten.chunk-store.chunk.fixed_v1\0");
    hasher.update(format!("molten.chunk-store.chunk.fixed_v1:{chunk_size_bytes}").as_bytes());
    hasher.update(b"\0");
    hasher.update(bytes);
    content_ref_from_blake3_hash(hasher.finalize())
}
