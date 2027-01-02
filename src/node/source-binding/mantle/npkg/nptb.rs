//! `NPTB` proof-table directory and `NLD1` proof-blob structural/digest verification.

pub(super) fn validate_nptb_and_nld1_entries(
    bytes: &[u8],
    ext: &super::super::types::NpkgV3ExtHeader,
) -> crate::failures::Result<usize> {
    let table_start =
        usize::try_from(ext.proof_table_offset_bytes).map_err(|_| super::invalid("proof_table_offset cast"))?;
    let table_end_u64 = ext
        .proof_table_offset_bytes
        .checked_add(ext.proof_table_len)
        .ok_or_else(|| super::invalid("proof_table end overflow"))?;
    let table_end = usize::try_from(table_end_u64).map_err(|_| super::invalid("proof_table_end cast"))?;
    let nptb_slice = bytes
        .get(table_start..table_end)
        .ok_or_else(|| super::invalid("npkg v3 proof_table slice out of bounds"))?;
    if *blake3::hash(nptb_slice).as_bytes() != ext.proof_table_blake3 {
        return Err(super::invalid("npkg v3 proof_table_blake3 digest mismatch"));
    }
    let dir_end = parse_nptb_dir_end(nptb_slice, ext)?;
    let entry_count_usize =
        usize::try_from(ext.proof_entry_count).map_err(|_| super::invalid("proof_entry_count cast overflow"))?;
    let bounds = ProofTableBounds {
        dir_end,
        proof_table_len: ext.proof_table_len,
    };
    let mut nld1_ranges = Vec::with_capacity(entry_count_usize);
    for idx in 0..entry_count_usize {
        let entry_offset_bytes = super::super::types::NPTB_HEADER_SIZE
            .checked_add(
                idx.checked_mul(super::super::types::NPTB_ENTRY_SIZE)
                    .ok_or_else(|| super::invalid("npkg v3 NPTB entry offset overflow"))?,
            )
            .ok_or_else(|| super::invalid("npkg v3 NPTB entry offset overflow"))?;
        let entry_end = entry_offset_bytes
            .checked_add(super::super::types::NPTB_ENTRY_SIZE)
            .ok_or_else(|| super::invalid("npkg v3 NPTB entry end overflow"))?;
        let entry = nptb_slice
            .get(entry_offset_bytes..entry_end)
            .ok_or_else(|| super::invalid("npkg v3 NPTB entry out of bounds"))?;
        nld1_ranges.push(validate_single_nld1_entry(nptb_slice, entry, bounds)?);
    }
    nld1_ranges.sort_unstable_by_key(|&(start, _)| start);
    if nld1_ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err(super::invalid("npkg v3 contains overlapping NLD1 proof blobs"));
    }
    debug_assert_eq!(nld1_ranges.len(), entry_count_usize);
    debug_assert!(nld1_ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0));
    Ok(entry_count_usize)
}

fn parse_nptb_dir_end(nptb_slice: &[u8], ext: &super::super::types::NpkgV3ExtHeader) -> crate::failures::Result<u64> {
    if nptb_slice.get(0..8) != Some(super::super::types::NPTB_V1_MAGIC.as_slice()) {
        return Err(super::invalid("npkg v3 NPTB proof table missing NPTB\\x01\\x00\\x00\\x00 magic"));
    }
    let nptb_entry_count = super::super::verify::read_u32_le(nptb_slice, 8, "npkg v3 nptb_entry_count")?;
    if nptb_entry_count != ext.proof_entry_count {
        return Err(super::invalid(format!(
            "npkg v3 nptb_entry_count {nptb_entry_count} mismatches extended header proof_entry_count {}",
            ext.proof_entry_count
        )));
    }
    let nptb_reserved = super::super::verify::read_u32_le(nptb_slice, 12, "npkg v3 nptb_reserved")?;
    if nptb_reserved != 0 {
        return Err(super::invalid(format!("npkg v3 nptb_reserved must be 0, got {nptb_reserved}")));
    }
    let dir_end = u64::try_from(super::super::types::NPTB_HEADER_SIZE)
        .ok()
        .and_then(|hdr| {
            u64::from(ext.proof_entry_count)
                .checked_mul(u64::try_from(super::super::types::NPTB_ENTRY_SIZE).ok()?)
                .and_then(|entries_len| hdr.checked_add(entries_len))
        })
        .ok_or_else(|| super::invalid("npkg v3 NPTB table length overflow"))?;
    if dir_end > ext.proof_table_len {
        return Err(super::invalid(format!(
            "npkg v3 NPTB proof_table_len {} is smaller than required directory {dir_end}",
            ext.proof_table_len
        )));
    }
    debug_assert_eq!(nptb_entry_count, ext.proof_entry_count);
    debug_assert!(dir_end <= ext.proof_table_len);
    Ok(dir_end)
}

#[derive(Clone, Copy)]
struct ProofTableBounds {
    dir_end: u64,
    proof_table_len: u64,
}

fn validate_single_nld1_entry(
    proof_table_slice: &[u8],
    entry: &[u8],
    bounds: ProofTableBounds,
) -> crate::failures::Result<(u64, u64)> {
    let expected_proof_blake3 = super::super::verify::read_bytes32(entry, 128, "npkg v3 nld1_b3")?;
    let nld1_off = super::super::verify::read_u64_le(entry, 160, "npkg v3 nld1_off")?;
    let nld1_len = super::super::verify::read_u64_le(entry, 168, "npkg v3 nld1_len")?;
    let entry_depth = super::super::verify::read_u32_le(entry, 184, "npkg v3 entry verification_depth")?;
    if entry_depth != super::super::types::NPKG_V3_VERIFICATION_DEPTH {
        return Err(super::invalid(format!(
            "npkg v3 entry verification_depth {entry_depth} must equal {}",
            super::super::types::NPKG_V3_VERIFICATION_DEPTH
        )));
    }
    let entry_reserved = super::super::verify::read_u32_le(entry, 188, "npkg v3 entry_reserved")?;
    if entry_reserved != 0 {
        return Err(super::invalid(format!("npkg v3 entry_reserved must be 0, got {entry_reserved}")));
    }

    if nld1_off < bounds.dir_end || !nld1_off.is_multiple_of(8) {
        return Err(super::invalid(format!(
            "npkg v3 proof-table-relative nld1_off {nld1_off} must be >= {} and 8-byte aligned",
            bounds.dir_end
        )));
    }
    if nld1_len < super::super::types::NLD1_MIN_LEN {
        return Err(super::invalid(format!(
            "npkg v3 nld1_len {nld1_len} is below minimum {}",
            super::super::types::NLD1_MIN_LEN
        )));
    }
    let nld1_end = nld1_off.checked_add(nld1_len).ok_or_else(|| super::invalid("npkg v3 nld1 range overflow"))?;
    if nld1_end > bounds.proof_table_len {
        return Err(super::invalid("npkg v3 NLD1 proof blob extends past end of proof_table"));
    }
    let start_usize = usize::try_from(nld1_off).map_err(|_| super::invalid("nld1_off cast"))?;
    let end_usize = usize::try_from(nld1_end).map_err(|_| super::invalid("nld1_end cast"))?;
    let nld1_slice = proof_table_slice
        .get(start_usize..end_usize)
        .ok_or_else(|| super::invalid("npkg v3 NLD1 proof blob out of bounds"))?;
    validate_nld1_blob(nld1_slice, &expected_proof_blake3)?;
    debug_assert!(nld1_off >= bounds.dir_end);
    debug_assert!(nld1_end <= bounds.proof_table_len);
    Ok((nld1_off, nld1_end))
}

fn validate_nld1_blob(nld1_slice: &[u8], expected_proof_blake3: &[u8; 32]) -> crate::failures::Result<()> {
    if nld1_slice.get(0..4) != Some(super::super::types::NLD1_MAGIC.as_slice()) {
        return Err(super::invalid("npkg v3 NLD1 proof blob missing NLD1 magic"));
    }
    let nld1_version = super::super::verify::read_u16_le(nld1_slice, 4, "npkg v3 NLD1 version")?;
    if nld1_version != super::super::types::NLD1_VERSION_V1 {
        return Err(super::invalid(format!(
            "unsupported npkg v3 NLD1 version {nld1_version}: expected {}",
            super::super::types::NLD1_VERSION_V1
        )));
    }
    let nld1_flags = super::super::verify::read_u16_le(nld1_slice, 6, "npkg v3 NLD1 flags")?;
    if nld1_flags != 0 {
        return Err(super::invalid(format!("npkg v3 NLD1 flags must be 0, got {nld1_flags}")));
    }
    let delta_decl_count = super::super::verify::read_u32_le(nld1_slice, 44, "npkg v3 NLD1 delta_decl_count")?;
    if delta_decl_count == 0 {
        return Err(super::invalid("npkg v3 NLD1 proof entry declares zero delta declarations"));
    }
    let header_prefix = nld1_slice
        .get(0..super::super::types::NLD1_HEADER_PREFIX_BYTES)
        .ok_or_else(|| super::invalid("npkg v3 NLD1 header prefix truncated"))?;
    let claimed_internal_digest = super::super::verify::read_bytes32(
        nld1_slice,
        super::super::types::NLD1_HEADER_PREFIX_BYTES,
        "npkg v3 NLD1 header digest",
    )?;
    let payload_after_header = nld1_slice
        .get(super::super::types::NLD1_HEADER_SIZE..)
        .ok_or_else(|| super::invalid("npkg v3 NLD1 proof blob truncated after 96-byte header"))?;
    if !payload_after_header.is_empty() && !payload_after_header.iter().any(|&byte| byte != 0) {
        return Err(super::invalid("npkg v3 NLD1 proof entry payload is all-zero"));
    }
    let mut internal_hasher = blake3::Hasher::new();
    internal_hasher.update(super::super::types::NLD1_DIGEST_DOMAIN);
    internal_hasher.update(header_prefix);
    internal_hasher.update(payload_after_header);
    if *internal_hasher.finalize().as_bytes() != claimed_internal_digest {
        return Err(super::invalid("npkg v3 NLD1 internal payload BLAKE3 header digest mismatch"));
    }
    if *blake3::hash(nld1_slice).as_bytes() != *expected_proof_blake3 {
        return Err(super::invalid("npkg v3 NLD1 proof_blake3 digest mismatch"));
    }
    debug_assert_eq!(nld1_version, super::super::types::NLD1_VERSION_V1);
    debug_assert!(delta_decl_count > 0);
    Ok(())
}
