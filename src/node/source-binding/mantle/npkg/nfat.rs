//! `NFAT` multi-ISA directory parsing and `exec_text`-to-`PT_LOAD(PF_X)` binding verification.

pub(super) fn validate_npkg_v3_payload_and_elf_binding(
    payload: &[u8],
    exec_text: &[u8],
    symbols: &[super::symbols::NpkgParsedSymbol],
) -> crate::failures::Result<()> {
    let mut syms_by_isa: std::collections::BTreeMap<super::symbols::NpkgIsaProfile, Vec<(usize, usize)>> =
        std::collections::BTreeMap::new();
    for sym in symbols {
        syms_by_isa
            .entry(sym.isa)
            .or_default()
            .push((sym.exec_offset_bytes, sym.exec_offset_bytes.saturating_add(sym.size_bytes)));
    }
    for spans in syms_by_isa.values_mut() {
        spans.sort_unstable();
    }

    if payload.get(0..8) == Some(super::super::types::NFAT_V1_MAGIC.as_slice()) {
        debug_assert_eq!(payload.get(0..8), Some(super::super::types::NFAT_V1_MAGIC.as_slice()));
        return validate_nfat_payload_and_elf_binding(payload, exec_text, symbols, &syms_by_isa);
    }
    if payload.get(0..4) == Some(super::elf::ELF_MAGIC.as_slice()) {
        if syms_by_isa.len() != 1 {
            return Err(super::invalid("npkg v3 single-ELF64 payload must have symbols for exactly one ISA"));
        }
        debug_assert_eq!(syms_by_isa.len(), 1);
        let (&isa, spans) = syms_by_isa
            .iter()
            .next()
            .ok_or_else(|| super::invalid("npkg v3 single-ELF64 payload has no symbols"))?;
        let expected_machine = isa
            .expected_e_machine()
            .ok_or_else(|| super::invalid("npkg v3 non-ELF ISA cannot carry raw ELF64 payload"))?;
        let pf_x_bytes = super::elf::validate_elf64_and_extract_pf_x(payload, expected_machine, isa)?;
        return verify_exec_text_matches_pf_x(exec_text, symbols, isa, spans, &pf_x_bytes);
    }
    Err(super::invalid("npkg v3 payload must be a valid NFAT\\x01\\x00\\x00\\x00 directory or ELF64 binary"))
}

fn parse_nfat_header(payload: &[u8]) -> crate::failures::Result<(usize, usize)> {
    if payload.len() < super::super::types::NFAT_HEADER_SIZE {
        return Err(super::invalid("npkg v3 NFAT payload header truncated"));
    }
    let slice_count = super::super::verify::read_u32_le(payload, 8, "npkg v3 NFAT slice_count")?;
    let nfat_reserved = super::super::verify::read_u32_le(payload, 12, "npkg v3 NFAT reserved")?;
    if nfat_reserved != 0 || slice_count == 0 || slice_count > super::super::types::NFAT_MAX_SLICES {
        return Err(super::invalid(format!(
            "npkg v3 NFAT invalid header: slice_count={slice_count} reserved={nfat_reserved}"
        )));
    }
    let count_usize = usize::try_from(slice_count).map_err(|_| super::invalid("NFAT slice_count cast"))?;
    let dir_end = super::super::types::NFAT_HEADER_SIZE
        .checked_add(
            count_usize
                .checked_mul(super::super::types::NFAT_RECORD_SIZE)
                .ok_or_else(|| super::invalid("NFAT dir overflow"))?,
        )
        .ok_or_else(|| super::invalid("NFAT dir end overflow"))?;
    if dir_end > payload.len() {
        return Err(super::invalid("npkg v3 NFAT directory extends past payload"));
    }
    debug_assert!(count_usize > 0);
    debug_assert!(dir_end <= payload.len());
    Ok((count_usize, dir_end))
}

fn validate_nfat_payload_and_elf_binding(
    payload: &[u8],
    exec_text: &[u8],
    symbols: &[super::symbols::NpkgParsedSymbol],
    syms_by_isa: &std::collections::BTreeMap<super::symbols::NpkgIsaProfile, Vec<(usize, usize)>>,
) -> crate::failures::Result<()> {
    let (count_usize, dir_end) = parse_nfat_header(payload)?;
    let mut seen_isas = std::collections::BTreeSet::new();
    let mut cursor = dir_end;
    for idx in 0..count_usize {
        let rec_off = usize::saturating_add(
            super::super::types::NFAT_HEADER_SIZE,
            idx.saturating_mul(super::super::types::NFAT_RECORD_SIZE),
        );
        let isa_wire_id = super::super::verify::read_u32_le(payload, rec_off, "NFAT isa_wire_id")?;
        let res0 = super::super::verify::read_u32_le(payload, rec_off.saturating_add(4), "NFAT reserved0")?;
        let slice_off = super::super::verify::read_u64_le(payload, rec_off.saturating_add(8), "NFAT slice_offset")?;
        let slice_len = super::super::verify::read_u64_le(payload, rec_off.saturating_add(16), "NFAT slice_len")?;
        let res1 = super::super::verify::read_u64_le(payload, rec_off.saturating_add(24), "NFAT reserved1")?;
        let slice_b3 = super::super::verify::read_bytes32(payload, rec_off.saturating_add(32), "NFAT slice_blake3")?;
        if !is_valid_nfat_slice_header(NfatSliceHeader {
            res0,
            res1,
            slice_off,
            slice_len,
        }) {
            return Err(super::invalid("npkg v3 NFAT slice record has invalid alignment, length, or reserved bytes"));
        }
        let isa = super::symbols::NpkgIsaProfile::from_wire_id(isa_wire_id)
            .ok_or_else(|| super::invalid(format!("npkg v3 NFAT unsupported ISA wire id {isa_wire_id}")))?;
        if !seen_isas.insert(isa) {
            return Err(super::invalid("npkg v3 NFAT contains duplicate ISA slice"));
        }
        let start = usize::try_from(slice_off).map_err(|_| super::invalid("NFAT slice_offset cast"))?;
        let len = usize::try_from(slice_len).map_err(|_| super::invalid("NFAT slice_len cast"))?;
        let end = start.checked_add(len).ok_or_else(|| super::invalid("NFAT slice end overflow"))?;
        if start < cursor || end > payload.len() {
            return Err(super::invalid("npkg v3 NFAT slice out of bounds or overlapping"));
        }
        cursor = end;
        let slice_bytes = &payload[start..end];
        if *blake3::hash(slice_bytes).as_bytes() != slice_b3 {
            return Err(super::invalid("npkg v3 NFAT slice BLAKE3 digest mismatch"));
        }
        let isa_spans = syms_by_isa
            .get(&isa)
            .ok_or_else(|| super::invalid("npkg v3 NFAT slice has no corresponding symtab entries"))?;
        if let Some(expected_machine) = isa.expected_e_machine() {
            let pf_x_bytes = super::elf::validate_elf64_and_extract_pf_x(slice_bytes, expected_machine, isa)?;
            verify_exec_text_matches_pf_x(exec_text, symbols, isa, isa_spans, &pf_x_bytes)?;
        }
    }
    for isa in syms_by_isa.keys() {
        if !seen_isas.contains(isa) {
            return Err(super::invalid("npkg v3 symtab ISA missing corresponding NFAT slice"));
        }
    }
    debug_assert_eq!(seen_isas.len(), count_usize);
    debug_assert!(cursor <= payload.len());
    Ok(())
}

struct NfatSliceHeader {
    res0: u32,
    res1: u64,
    slice_off: u64,
    slice_len: u64,
}

const fn is_valid_nfat_slice_header(header: NfatSliceHeader) -> bool {
    let is_reserved_zero = header.res0 == 0 && header.res1 == 0;
    is_reserved_zero && header.slice_len != 0 && header.slice_off.is_multiple_of(8)
}

fn verify_exec_text_matches_pf_x(
    exec_text: &[u8],
    all_symbols: &[super::symbols::NpkgParsedSymbol],
    isa: super::symbols::NpkgIsaProfile,
    isa_spans: &[(usize, usize)],
    elf_pf_x_bytes: &[u8],
) -> crate::failures::Result<()> {
    let total_sym_bytes: usize = isa_spans.iter().map(|&(s, e)| e.saturating_sub(s)).sum();
    let mut concat = Vec::with_capacity(total_sym_bytes);
    for &(start, end) in isa_spans {
        let slice =
            exec_text.get(start..end).ok_or_else(|| super::invalid("npkg v3 symbol exec_text out of bounds"))?;
        concat.extend_from_slice(slice);
    }
    if elf_pf_x_bytes == concat.as_slice() {
        debug_assert_eq!(concat.len(), total_sym_bytes);
        return Ok(());
    }

    let (Some(&(first_start, _)), Some(&(_, last_end))) = (isa_spans.first(), isa_spans.last()) else {
        return Err(super::invalid("npkg v3 split-brain detected: ELF64 PT_LOAD(PF_X) bytes do not match exec_text"));
    };
    let Some(end) = first_start.checked_add(elf_pf_x_bytes.len()) else {
        return Err(super::invalid("npkg v3 split-brain detected: ELF64 PT_LOAD(PF_X) bytes do not match exec_text"));
    };
    if end < last_end || end > exec_text.len() {
        return Err(super::invalid("npkg v3 split-brain detected: ELF64 PT_LOAD(PF_X) bytes do not match exec_text"));
    }
    let has_other_isa_overlap = all_symbols.iter().any(|sym| {
        sym.isa != isa
            && sym.exec_offset_bytes < end
            && sym.exec_offset_bytes.saturating_add(sym.size_bytes) > first_start
    });
    if !has_other_isa_overlap
        && exec_text.get(first_start..end) == Some(elf_pf_x_bytes)
        && super::symbols::verify_npkg_exec_gap_padding(&exec_text[last_end..end], last_end, isa).is_ok()
    {
        debug_assert!(end <= exec_text.len());
        return Ok(());
    }

    Err(super::invalid("npkg v3 split-brain detected: ELF64 PT_LOAD(PF_X) bytes do not match exec_text"))
}
