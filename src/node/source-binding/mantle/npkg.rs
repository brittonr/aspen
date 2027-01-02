//! `.npkg v3` header and extended-header verification entrypoint.

#[path = "npkg/elf.rs"]
mod elf;
#[path = "npkg/nfat.rs"]
mod fatbin;
#[path = "npkg/sections.rs"]
mod parts;
#[path = "npkg/nptb.rs"]
mod proofs;
#[path = "npkg/symtab.rs"]
mod symbols;

fn invalid(message: impl Into<String>) -> crate::failures::Failure {
    super::super::invalid(message)
}

/// Validates the real 576-byte `.npkg v3` binary container layout matching `noble-pack/src/v3.rs`:
/// - `bytes.len() >= 576`, `bytes[0..8] == b"NPKG\x03\x00\x00\x00"`, `version` at `8..12 == 3`,
///   `flags` at `12..16` has `NPKG_FLAG_HAS_PROOF_TABLE` (`1 << 6`) set
/// - `total_file_len` at `240..248 == bytes.len()`, reserved `bytes[248..256] == 0`
/// - `ext_hdr_blake3` at `448..480 == blake3(b"noble-npkg-v3-ext-hdr/v1\0" || &bytes[512..576])`
/// - `header_blake3` at `480..512 == blake3(&bytes[0..480])`
/// - Extended header `[512..576]`: aligned `proof_table_offset` (at least 576), in-bounds
///   `proof_table_len` (at least 16), `proof_entry_count` in `1..=4096`, `proof_entry_size == 256`,
///   `verification_depth == 3`, `ext_reserved == 0`, `proof_table_blake3 == blake3(nptb_slice)`
/// - `NPTB\x01\x00\x00\x00` proof table + every 256-byte entry (`nld1_b3` at `[128..160]`,
///   `proof_table`-relative aligned `nld1_off` at `[160..168]`, `nld1_len` at `[168..176]`,
///   `verification_depth == 3` at `[184..188]`, `entry_reserved == 0` at `[188..192]`) referencing
///   non-overlapping `NLD1` v1 (`flags == 0`, `delta_decl_count >= 1`, internal
///   `noble-lean-delta-export/v1\0` digest verified) blobs inside `proof_table_slice`.
///
/// Honest non-claim: this validates BLAKE3 + `.npkg v3` container/proof-table integrity only; it
/// does NOT replay Lean CIC proof terms or verify LMS signatures.
pub fn validate_npkg_v3_bytes(bytes: &[u8]) -> crate::failures::Result<super::types::NpkgV3Verification> {
    if bytes.len() < super::types::NPKG_V3_HEADER_SIZE {
        return Err(invalid(format!(
            "npkg v3 bundle is truncated: {} bytes is below required {}-byte header",
            bytes.len(),
            super::types::NPKG_V3_HEADER_SIZE
        )));
    }
    let total_file_len_actual = u64::try_from(bytes.len()).map_err(|_| invalid("npkg v3 bundle size overflow"))?;
    if bytes.get(0..8) != Some(super::types::NPKG_V3_MAGIC.as_slice()) {
        return Err(invalid("npkg v3 bundle missing NPKG\\x03\\x00\\x00\\x00 header magic"));
    }
    let version = super::verify::read_u32_le(bytes, 8, "npkg v3 version")?;
    if version != super::types::NPKG_VERSION_V3 {
        return Err(invalid(format!(
            "unsupported npkg bundle version {version}: expected {}",
            super::types::NPKG_VERSION_V3
        )));
    }
    let flags = super::verify::read_u32_le(bytes, 12, "npkg v3 flags")?;
    if (flags & super::types::NPKG_FLAG_HAS_PROOF_TABLE) == 0 {
        return Err(invalid("npkg v3 flags missing NPKG_FLAG_HAS_PROOF_TABLE (1 << 6)"));
    }
    let declared_file_len = super::verify::read_u64_le(bytes, 240, "npkg v3 total_file_len")?;
    if declared_file_len != total_file_len_actual {
        return Err(invalid(format!(
            "npkg v3 total_file_len mismatch: header declares {declared_file_len}, actual {total_file_len_actual}"
        )));
    }
    let header_reserved = super::verify::read_u64_le(bytes, 248, "npkg v3 reserved")?;
    if header_reserved != 0 {
        return Err(invalid(format!("npkg v3 reserved field [248..256] must be 0, got {header_reserved}")));
    }
    let ext_hdr_slice = bytes
        .get(512..super::types::NPKG_V3_HEADER_SIZE)
        .ok_or_else(|| invalid("npkg v3 bundle truncated at extended header"))?;
    let expected_ext_hdr_blake3 = super::verify::read_bytes32(bytes, 448, "npkg v3 ext_hdr_blake3")?;
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::types::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(ext_hdr_slice);
    if *ext_hasher.finalize().as_bytes() != expected_ext_hdr_blake3 {
        return Err(invalid("npkg v3 ext_hdr_blake3 digest mismatch"));
    }
    let base_hdr_prefix = bytes.get(0..480).ok_or_else(|| invalid("npkg v3 bundle truncated at base header"))?;
    let expected_header_blake3 = super::verify::read_bytes32(bytes, 480, "npkg v3 header_blake3")?;
    if *blake3::hash(base_hdr_prefix).as_bytes() != expected_header_blake3 {
        return Err(invalid("npkg v3 header_blake3 digest mismatch"));
    }

    let ext = parse_npkg_v3_ext_header(bytes, total_file_len_actual)?;
    let parsed_sections = parts::parse_and_validate_npkg_v3_sections(bytes, total_file_len_actual, &ext)?;
    let symbols = symbols::validate_npkg_v3_symtab_and_exec_text(
        parsed_sections.symtab,
        parsed_sections.exec_text,
        parsed_sections.symtab_count,
    )?;
    fatbin::validate_npkg_v3_payload_and_elf_binding(parsed_sections.payload, parsed_sections.exec_text, &symbols)?;
    let nld1_entry_count = proofs::validate_nptb_and_nld1_entries(bytes, &ext)?;
    debug_assert_eq!(declared_file_len, total_file_len_actual);
    debug_assert!(nld1_entry_count > 0);
    Ok(super::types::NpkgV3Verification {
        blake3: blake3::hash(bytes),
        size_bytes: total_file_len_actual,
        nld1_entry_count,
    })
}

fn parse_npkg_v3_ext_header(
    bytes: &[u8],
    total_file_len: u64,
) -> crate::failures::Result<super::types::NpkgV3ExtHeader> {
    let proof_table_offset_bytes = super::verify::read_u64_le(bytes, 512, "npkg v3 proof_table_offset")?;
    let header_size_bytes =
        u64::try_from(super::types::NPKG_V3_HEADER_SIZE).map_err(|_| invalid("header size overflow"))?;
    if proof_table_offset_bytes < header_size_bytes || !proof_table_offset_bytes.is_multiple_of(8) {
        return Err(invalid(format!(
            "npkg v3 proof_table_offset {proof_table_offset_bytes} must be >= {} and 8-byte aligned",
            super::types::NPKG_V3_HEADER_SIZE
        )));
    }
    let proof_table_len = super::verify::read_u64_le(bytes, 520, "npkg v3 proof_table_len")?;
    let nptb_header_u64 =
        u64::try_from(super::types::NPTB_HEADER_SIZE).map_err(|_| invalid("nptb header size overflow"))?;
    if proof_table_len < nptb_header_u64 {
        return Err(invalid(format!(
            "npkg v3 proof_table_len {proof_table_len} is below minimum {}",
            super::types::NPTB_HEADER_SIZE
        )));
    }
    let proof_table_end = proof_table_offset_bytes
        .checked_add(proof_table_len)
        .ok_or_else(|| invalid("npkg v3 proof_table range overflow"))?;
    if proof_table_end > total_file_len {
        return Err(invalid("npkg v3 proof_table extends past end of file"));
    }
    let proof_entry_count = super::verify::read_u32_le(bytes, 528, "npkg v3 proof_entry_count")?;
    if !(1..=super::types::NPTB_MAX_ENTRIES).contains(&proof_entry_count) {
        return Err(invalid(format!(
            "npkg v3 proof_entry_count {proof_entry_count} must be in 1..={}",
            super::types::NPTB_MAX_ENTRIES
        )));
    }
    let proof_entry_size_bytes = super::verify::read_u32_le(bytes, 532, "npkg v3 proof_entry_size")?;
    let expected_entry_size_bytes =
        u32::try_from(super::types::NPTB_ENTRY_SIZE).map_err(|_| invalid("entry size overflow"))?;
    if proof_entry_size_bytes != expected_entry_size_bytes {
        return Err(invalid(format!(
            "npkg v3 proof_entry_size {proof_entry_size_bytes} must equal {}",
            super::types::NPTB_ENTRY_SIZE
        )));
    }
    let verification_depth = super::verify::read_u32_le(bytes, 536, "npkg v3 verification_depth")?;
    if verification_depth != super::types::NPKG_V3_VERIFICATION_DEPTH {
        return Err(invalid(format!(
            "npkg v3 verification_depth {verification_depth} must equal {}",
            super::types::NPKG_V3_VERIFICATION_DEPTH
        )));
    }
    let ext_reserved = super::verify::read_u32_le(bytes, 540, "npkg v3 ext_reserved")?;
    if ext_reserved != 0 {
        return Err(invalid(format!("npkg v3 ext_reserved must be 0, got {ext_reserved}")));
    }
    let proof_table_blake3 = super::verify::read_bytes32(bytes, 544, "npkg v3 proof_table_blake3")?;
    debug_assert!(proof_table_end <= total_file_len);
    debug_assert!(proof_entry_count >= 1);
    Ok(super::types::NpkgV3ExtHeader {
        proof_table_offset_bytes,
        proof_table_len,
        proof_entry_count,
        proof_table_blake3,
    })
}
