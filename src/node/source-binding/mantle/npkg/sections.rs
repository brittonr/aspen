//! Pairwise-disjoint `.npkg v3` section extraction and per-section BLAKE3 verification.

pub(super) struct NpkgV3Sections<'a> {
    pub(super) symtab: &'a [u8],
    pub(super) symtab_count: u32,
    pub(super) payload: &'a [u8],
    pub(super) exec_text: &'a [u8],
}

struct HeaderRanges {
    artifact_blake3: [u8; 32],
    symtab_span: (u64, u64),
    symtab_count: u32,
    metadata_span: (u64, u64),
    payload_span: (u64, u64),
    exec_text_span: (u64, u64),
    witness_span: (u64, u64),
    approval_span: (u64, u64),
    digests: [[u8; 32]; 6],
}

fn checked_npkg_section<'a>(
    bytes: &'a [u8],
    total_file_len: u64,
    span: (u64, u64),
    label: &str,
) -> crate::failures::Result<&'a [u8]> {
    let (offset, len) = span;
    if len == 0 {
        if offset != 0 {
            return Err(super::invalid(format!("npkg v3 empty section {label} must have offset 0")));
        }
        debug_assert_eq!(offset, 0);
        return Ok(&[]);
    }
    let header_u64 =
        u64::try_from(super::super::types::NPKG_V3_HEADER_SIZE).map_err(|_| super::invalid("header size overflow"))?;
    if offset < header_u64 {
        return Err(super::invalid(format!(
            "npkg v3 section {label} offset {offset} overlaps {}-byte header",
            super::super::types::NPKG_V3_HEADER_SIZE
        )));
    }
    let end = offset.checked_add(len).ok_or_else(|| super::invalid(format!("npkg v3 {label} range overflow")))?;
    if end > total_file_len {
        return Err(super::invalid(format!("npkg v3 section {label} extends past end of file")));
    }
    debug_assert!(end <= total_file_len);
    let start_usize = usize::try_from(offset).map_err(|_| super::invalid(format!("npkg v3 {label} offset cast")))?;
    let end_usize = usize::try_from(end).map_err(|_| super::invalid(format!("npkg v3 {label} end cast")))?;
    bytes
        .get(start_usize..end_usize)
        .ok_or_else(|| super::invalid(format!("npkg v3 section {label} out of bounds")))
}

fn read_header_ranges(bytes: &[u8]) -> crate::failures::Result<HeaderRanges> {
    let artifact_blake3 = super::super::verify::read_bytes32(bytes, 112, "npkg v3 artifact_blake3")?;
    let symtab_off = super::super::verify::read_u64_le(bytes, 144, "npkg v3 symtab_offset")?;
    let symtab_count = super::super::verify::read_u32_le(bytes, 152, "npkg v3 symtab_count")?;
    let symtab_entry_size_bytes = super::super::verify::read_u32_le(bytes, 156, "npkg v3 symtab_entry_size")?;
    let metadata_span = (
        super::super::verify::read_u64_le(bytes, 160, "npkg v3 metadata_offset")?,
        super::super::verify::read_u64_le(bytes, 168, "npkg v3 metadata_len")?,
    );
    let payload_span = (
        super::super::verify::read_u64_le(bytes, 176, "npkg v3 payload_offset")?,
        super::super::verify::read_u64_le(bytes, 184, "npkg v3 payload_len")?,
    );
    let exec_text_span = (
        super::super::verify::read_u64_le(bytes, 192, "npkg v3 exec_text_offset")?,
        super::super::verify::read_u64_le(bytes, 200, "npkg v3 exec_text_len")?,
    );
    let witness_span = (
        super::super::verify::read_u64_le(bytes, 208, "npkg v3 witness_offset")?,
        super::super::verify::read_u64_le(bytes, 216, "npkg v3 witness_len")?,
    );
    let approval_span = (
        super::super::verify::read_u64_le(bytes, 224, "npkg v3 approval_offset")?,
        super::super::verify::read_u64_le(bytes, 232, "npkg v3 approval_len")?,
    );
    if symtab_count == 0
        || symtab_count > super::super::types::NPKG_MAX_SYMBOLS
        || symtab_entry_size_bytes != super::super::types::NPKG_SYMTAB_ENTRY_SIZE
    {
        return Err(super::invalid(format!(
            "npkg v3 invalid symtab header: count={symtab_count} entry_size={symtab_entry_size_bytes}"
        )));
    }
    if metadata_span.1 == 0 || payload_span.1 == 0 || exec_text_span.1 == 0 {
        return Err(super::invalid("npkg v3 metadata, payload, and exec_text sections must all be non-empty"));
    }
    let symtab_len = u64::from(symtab_count)
        .checked_mul(u64::from(symtab_entry_size_bytes))
        .ok_or_else(|| super::invalid("npkg v3 symtab length overflow"))?;
    let digests = [
        super::super::verify::read_bytes32(bytes, 256, "npkg v3 symtab_blake3")?,
        super::super::verify::read_bytes32(bytes, 288, "npkg v3 metadata_blake3")?,
        super::super::verify::read_bytes32(bytes, 320, "npkg v3 payload_blake3")?,
        super::super::verify::read_bytes32(bytes, 352, "npkg v3 exec_text_blake3")?,
        super::super::verify::read_bytes32(bytes, 384, "npkg v3 witness_blake3")?,
        super::super::verify::read_bytes32(bytes, 416, "npkg v3 approval_blake3")?,
    ];
    debug_assert!(symtab_count > 0);
    debug_assert!(symtab_len > 0);
    Ok(HeaderRanges {
        artifact_blake3,
        symtab_span: (symtab_off, symtab_len),
        symtab_count,
        metadata_span,
        payload_span,
        exec_text_span,
        witness_span,
        approval_span,
        digests,
    })
}

fn verify_disjoint_regions(
    ranges: &HeaderRanges,
    ext: &super::super::types::NpkgV3ExtHeader,
) -> crate::failures::Result<()> {
    let mut regions: Vec<(u64, u64)> = Vec::with_capacity(8);
    let header_u64 =
        u64::try_from(super::super::types::NPKG_V3_HEADER_SIZE).map_err(|_| super::invalid("header size overflow"))?;
    regions.push((0, header_u64));
    for (off, len) in [
        ranges.symtab_span,
        ranges.metadata_span,
        ranges.payload_span,
        ranges.exec_text_span,
        ranges.witness_span,
        ranges.approval_span,
        (ext.proof_table_offset_bytes, ext.proof_table_len),
    ] {
        if len > 0 {
            let end = off.checked_add(len).ok_or_else(|| super::invalid("npkg v3 section region overflow"))?;
            regions.push((off, end));
        }
    }
    regions.sort_unstable();
    for pair in regions.windows(2) {
        if let [prev, curr] = pair
            && prev.1 > curr.0
        {
            return Err(super::invalid(
                "npkg v3 sections overlap (header/symtab/metadata/payload/exec_text/proof_table must be pairwise disjoint)",
            ));
        }
    }
    debug_assert!(!regions.is_empty());
    debug_assert!(regions.windows(2).all(|pair| pair[0].1 <= pair[1].0));
    Ok(())
}

pub(super) fn parse_and_validate_npkg_v3_sections<'a>(
    bytes: &'a [u8],
    total_file_len: u64,
    ext: &super::super::types::NpkgV3ExtHeader,
) -> crate::failures::Result<NpkgV3Sections<'a>> {
    let ranges = read_header_ranges(bytes)?;
    let symtab = checked_npkg_section(bytes, total_file_len, ranges.symtab_span, "symtab")?;
    let metadata = checked_npkg_section(bytes, total_file_len, ranges.metadata_span, "metadata")?;
    let payload = checked_npkg_section(bytes, total_file_len, ranges.payload_span, "payload")?;
    let exec_text = checked_npkg_section(bytes, total_file_len, ranges.exec_text_span, "exec_text")?;
    let witness = checked_npkg_section(bytes, total_file_len, ranges.witness_span, "witness")?;
    let approval = checked_npkg_section(bytes, total_file_len, ranges.approval_span, "approval")?;
    verify_disjoint_regions(&ranges, ext)?;

    if *blake3::hash(symtab).as_bytes() != ranges.digests[0] {
        return Err(super::invalid("npkg v3 symtab_blake3 digest mismatch"));
    }
    if *blake3::hash(metadata).as_bytes() != ranges.digests[1] {
        return Err(super::invalid("npkg v3 metadata_blake3 digest mismatch"));
    }
    let payload_digest = *blake3::hash(payload).as_bytes();
    if payload_digest != ranges.digests[2] {
        return Err(super::invalid("npkg v3 payload_blake3 digest mismatch"));
    }
    if ranges.artifact_blake3 != payload_digest {
        return Err(super::invalid("npkg v3 artifact_blake3 does not match payload digest"));
    }
    if *blake3::hash(exec_text).as_bytes() != ranges.digests[3] {
        return Err(super::invalid("npkg v3 exec_text_blake3 digest mismatch"));
    }
    if ranges.witness_span.1 > 0 && *blake3::hash(witness).as_bytes() != ranges.digests[4] {
        return Err(super::invalid("npkg v3 witness_blake3 digest mismatch"));
    }
    if ranges.approval_span.1 > 0 && *blake3::hash(approval).as_bytes() != ranges.digests[5] {
        return Err(super::invalid("npkg v3 approval_blake3 digest mismatch"));
    }
    debug_assert_eq!(ranges.artifact_blake3, payload_digest);
    debug_assert!(!exec_text.is_empty());
    Ok(NpkgV3Sections {
        symtab,
        symtab_count: ranges.symtab_count,
        payload,
        exec_text,
    })
}
