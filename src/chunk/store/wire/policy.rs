//! Transform policy: parsing, shape validation, write admission, and the unsupported-transform
//! message.

pub(super) fn parse_transforms_field(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<crate::blocks::ChunkTransforms> {
    let fields = value
        .collect_simple_record("transforms", Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <transforms ...> field"))?;
    let transform_record = fields[0]
        .collect_simple_record("transforms-v1", Some(6))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <transforms-v1 ...> value"))?;
    crate::blocks::tree::wire::fields::require_schema(
        &transform_record[0],
        crate::blocks::tree::wire::CHUNK_TRANSFORMS_SCHEMA,
        crate::codec::FieldLabel("chunk transforms"),
    )?;
    let compression = crate::blocks::tree::wire::fields::record_string(&transform_record[1], "compression")?;
    let encryption = crate::blocks::tree::wire::fields::record_string(&transform_record[2], "encryption")?;
    let ordering = crate::blocks::tree::wire::fields::record_string(&transform_record[3], "ordering")?;
    let confidentiality = crate::blocks::tree::wire::fields::record_string(&transform_record[4], "confidentiality")?;
    let protected_commitment_ref =
        crate::blocks::tree::wire::fields::record_optional_string(&transform_record[5], "protected-commitment")?;
    debug_assert!(value.is_record());
    debug_assert!(fields[0].is_record());
    Ok(crate::blocks::ChunkTransforms {
        compression,
        encryption,
        ordering,
        confidentiality,
        protected_commitment_ref,
    })
}

pub(super) fn validate_transform_shape(transforms: &crate::blocks::ChunkTransforms) -> crate::failures::Result<()> {
    if transforms.compression != "none" && transforms.compression != "zstd-placeholder" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported chunk compression mode {}",
            transforms.compression
        )));
    }
    if transforms.encryption != "none" && transforms.encryption != "protected-commitment" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported chunk encryption mode {}",
            transforms.encryption
        )));
    }
    if transforms.confidentiality != "public" && transforms.confidentiality != "confidential" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported chunk confidentiality mode {}",
            transforms.confidentiality
        )));
    }
    let expected_ordering = match (transforms.compression.as_str(), transforms.encryption.as_str()) {
        ("none", "none") => "identity",
        ("zstd-placeholder", "none") => "compress",
        ("none", "protected-commitment") => "encrypt",
        ("zstd-placeholder", "protected-commitment") => "compress-then-encrypt",
        _ => {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "unsupported chunk transform pair compression={} encryption={}",
                transforms.compression, transforms.encryption
            )));
        }
    };
    if transforms.ordering != expected_ordering {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk transform ordering {} does not match expected {expected_ordering}",
            transforms.ordering
        )));
    }
    if transforms.confidentiality == "confidential" {
        let Some(commitment_ref) = &transforms.protected_commitment_ref else {
            return Err(crate::failures::Failure::invalid_harness(
                "confidential chunk transforms require a protected commitment ref",
            ));
        };
        crate::blocks::tree::wire::decode::validate_content_ref_field(
            commitment_ref,
            crate::codec::FieldLabel("confidential chunk protected commitment ref"),
        )?;
        if transforms.encryption != "protected-commitment" {
            return Err(crate::failures::Failure::invalid_harness(
                "confidential chunk transforms require protected-commitment encryption",
            ));
        }
    }
    debug_assert_eq!(transforms.ordering, expected_ordering);
    debug_assert!(!transforms.confidentiality.is_empty());
    Ok(())
}

pub(in crate::blocks) fn validate_put_transforms(
    transforms: &crate::blocks::ChunkTransforms,
) -> crate::failures::Result<()> {
    validate_transform_shape(transforms)?;
    if transforms.confidentiality == "confidential" {
        return Err(crate::failures::Failure::invalid_harness(
            "confidential chunk-store writes require a protected encryption implementation before chunk refs may be emitted",
        ));
    }
    if transforms != &crate::blocks::ChunkTransforms::public_plaintext() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported chunk-store transform for writes: compression={} encryption={} ordering={}",
            transforms.compression, transforms.encryption, transforms.ordering
        )));
    }
    Ok(())
}

pub(in crate::blocks) fn unsupported_transform_message(manifest: &crate::blocks::ChunkManifest) -> Option<String> {
    let supported = crate::blocks::ChunkTransforms::public_plaintext();
    if manifest.transforms != supported {
        return Some(format!(
            "unsupported chunk-store transform for {}: compression={} encryption={} ordering={} confidentiality={}",
            manifest.manifest_ref,
            manifest.transforms.compression,
            manifest.transforms.encryption,
            manifest.transforms.ordering,
            manifest.transforms.confidentiality
        ));
    }
    for chunk in &manifest.chunks {
        if chunk.transforms != supported {
            return Some(format!(
                "unsupported chunk-store transform for chunk {}: compression={} encryption={} ordering={} confidentiality={}",
                chunk.chunk_ref,
                chunk.transforms.compression,
                chunk.transforms.encryption,
                chunk.transforms.ordering,
                chunk.transforms.confidentiality
            ));
        }
    }
    debug_assert_eq!(manifest.transforms, supported);
    debug_assert!(manifest.chunks.iter().all(|chunk| chunk.transforms == supported));
    None
}

pub(super) struct FixedChunkLayout {
    pub(super) total_len: u64,
    pub(super) chunk_size_bytes: u64,
}

pub(super) fn validate_fixed_chunk_lengths(
    layout: FixedChunkLayout,
    chunks: &[crate::blocks::ChunkRef],
) -> crate::failures::Result<()> {
    let reconstructed = chunks.iter().map(|chunk| chunk.length_bytes).sum::<u64>();
    if reconstructed != layout.total_len {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk manifest total length mismatch: refs sum to {reconstructed}, expected {}",
            layout.total_len
        )));
    }
    if layout.total_len == 0 {
        if !chunks.is_empty() {
            return Err(crate::failures::Failure::invalid_harness("empty object manifest must not contain chunks"));
        }
        return Ok(());
    }
    for (index, chunk) in chunks.iter().enumerate() {
        let is_last = index.saturating_add(1) == chunks.len();
        if !is_last && chunk.length_bytes != layout.chunk_size_bytes {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "non-final fixed_v1 chunk {index} has length {}, expected {}",
                chunk.length_bytes, layout.chunk_size_bytes
            )));
        }
        if is_last && (chunk.length_bytes == 0 || chunk.length_bytes > layout.chunk_size_bytes) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "final fixed_v1 chunk {index} has invalid length {} for chunk size {}",
                chunk.length_bytes, layout.chunk_size_bytes
            )));
        }
    }
    debug_assert_eq!(reconstructed, layout.total_len);
    debug_assert!(!chunks.is_empty());
    Ok(())
}
