//! `.npkg v3` ISA profile definitions, symbol table decoding, and inert gap-padding checks.

const AARCH64_NOP_LE: [u8; 4] = [0x1f, 0x20, 0x03, 0xd5];
const RISCV64_NOP_LE: [u8; 4] = [0x13, 0x00, 0x00, 0x00];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[octet::sealed_enum]
pub(super) enum NpkgIsaProfile {
    X86_64Avx512Vl,
    X86_64Avx2,
    X86_64Baseline,
    Aarch64Neon,
    Wasm32,
    Riscv64,
}

impl NpkgIsaProfile {
    pub(super) const fn from_wire_id(id: u32) -> Option<Self> {
        match id {
            1 => Some(Self::X86_64Avx512Vl),
            2 => Some(Self::X86_64Avx2),
            3 => Some(Self::X86_64Baseline),
            4 => Some(Self::Aarch64Neon),
            5 => Some(Self::Wasm32),
            6 => Some(Self::Riscv64),
            _ => None,
        }
    }

    fn parse_strict(raw: &str) -> Option<Self> {
        match raw {
            "x86_64-avx512vl" => Some(Self::X86_64Avx512Vl),
            "x86_64-avx2" => Some(Self::X86_64Avx2),
            "x86_64-baseline" => Some(Self::X86_64Baseline),
            "aarch64-neon" => Some(Self::Aarch64Neon),
            "wasm32" => Some(Self::Wasm32),
            "riscv64" => Some(Self::Riscv64),
            _ => None,
        }
    }

    pub(super) const fn expected_e_machine(self) -> Option<u16> {
        match self {
            Self::X86_64Avx512Vl | Self::X86_64Avx2 | Self::X86_64Baseline => Some(super::elf::EM_X86_64),
            Self::Aarch64Neon => Some(super::elf::EM_AARCH64),
            Self::Riscv64 => Some(super::elf::EM_RISCV),
            Self::Wasm32 => None,
        }
    }
}

pub(super) struct NpkgParsedSymbol {
    pub(super) exec_offset_bytes: usize,
    pub(super) size_bytes: usize,
    pub(super) isa: NpkgIsaProfile,
}

fn decode_npkg_nul_padded_ascii<'a>(slice: &'a [u8], field: &str) -> crate::failures::Result<&'a str> {
    let first_nul = slice
        .iter()
        .position(|&byte| byte == 0)
        .ok_or_else(|| super::invalid(format!("npkg v3 {field} missing NUL terminator")))?;
    if first_nul == 0 {
        return Err(super::invalid(format!("npkg v3 {field} must not be empty")));
    }
    if slice[first_nul..].iter().any(|&byte| byte != 0) {
        return Err(super::invalid(format!("npkg v3 {field} has non-zero trailing padding")));
    }
    let raw = &slice[..first_nul];
    if raw.iter().any(|&byte| byte < 0x20 || byte == 0x7f) {
        return Err(super::invalid(format!("npkg v3 {field} contains control bytes")));
    }
    std::str::from_utf8(raw).map_err(|_| super::invalid(format!("npkg v3 {field} is not valid UTF-8")))
}

pub(super) fn verify_npkg_exec_gap_padding(
    gap: &[u8],
    gap_offset_bytes: usize,
    isa: NpkgIsaProfile,
) -> crate::failures::Result<()> {
    if gap.is_empty() {
        return Ok(());
    }
    match isa {
        NpkgIsaProfile::X86_64Baseline | NpkgIsaProfile::X86_64Avx2 | NpkgIsaProfile::X86_64Avx512Vl => {
            if gap.iter().any(|&byte| byte != 0x00 && byte != 0x90 && byte != 0xcc) {
                return Err(super::invalid("npkg v3 exec_text x86_64 gap contains non-inert bytes"));
            }
            debug_assert!(!gap.is_empty());
            Ok(())
        }
        NpkgIsaProfile::Aarch64Neon => {
            if gap.iter().all(|&byte| byte == 0x00) {
                return Ok(());
            }
            if !gap_offset_bytes.is_multiple_of(4) || !gap.len().is_multiple_of(4) {
                return Err(super::invalid("npkg v3 exec_text aarch64 gap is not 4-byte aligned"));
            }
            if gap.chunks_exact(4).any(|word| word != [0, 0, 0, 0] && word != AARCH64_NOP_LE) {
                return Err(super::invalid("npkg v3 exec_text aarch64 gap contains non-inert words"));
            }
            debug_assert!(gap.len().is_multiple_of(4));
            Ok(())
        }
        NpkgIsaProfile::Riscv64 => {
            if gap.iter().all(|&byte| byte == 0x00) {
                return Ok(());
            }
            if !gap_offset_bytes.is_multiple_of(4) || !gap.len().is_multiple_of(4) {
                return Err(super::invalid("npkg v3 exec_text riscv64 gap is not 4-byte aligned"));
            }
            if gap.chunks_exact(4).any(|word| word != [0, 0, 0, 0] && word != RISCV64_NOP_LE) {
                return Err(super::invalid("npkg v3 exec_text riscv64 gap contains non-inert words"));
            }
            Ok(())
        }
        NpkgIsaProfile::Wasm32 => {
            if gap.iter().any(|&byte| byte != 0x00) {
                return Err(super::invalid("npkg v3 exec_text wasm32 gap contains non-zero bytes"));
            }
            Ok(())
        }
    }
}

pub(super) fn validate_npkg_v3_symtab_and_exec_text(
    symtab: &[u8],
    exec_text: &[u8],
    symtab_count: u32,
) -> crate::failures::Result<Vec<NpkgParsedSymbol>> {
    let count = usize::try_from(symtab_count).map_err(|_| super::invalid("symtab_count cast"))?;
    let entry_size_bytes = usize::try_from(super::super::types::NPKG_SYMTAB_ENTRY_SIZE)
        .map_err(|_| super::invalid("symtab_entry_size cast"))?;
    let mut symbols = Vec::with_capacity(count);
    let mut intervals: Vec<(usize, usize, NpkgIsaProfile)> = Vec::with_capacity(count);
    let mut seen: std::collections::BTreeSet<(&str, NpkgIsaProfile)> = std::collections::BTreeSet::new();

    for idx in 0..count {
        let base = idx.checked_mul(entry_size_bytes).ok_or_else(|| super::invalid("symtab entry offset overflow"))?;
        let entry = symtab
            .get(base..base.saturating_add(entry_size_bytes))
            .ok_or_else(|| super::invalid("symtab entry truncated"))?;
        let name =
            decode_npkg_nul_padded_ascii(&entry[0..super::super::types::NPKG_SYM_NAME_MAX], "symtab symbol name")?;
        let offset_bytes = super::super::verify::read_u32_le(entry, 64, "symtab exec_offset")?;
        let size_bytes = super::super::verify::read_u32_le(entry, 68, "symtab size")?;
        let sym_reserved = super::super::verify::read_u32_le(entry, 76, "symtab reserved")?;
        if sym_reserved != 0 || size_bytes == 0 {
            return Err(super::invalid("npkg v3 symtab entry has non-zero reserved field or zero size"));
        }
        let start = usize::try_from(offset_bytes).map_err(|_| super::invalid("symtab offset cast"))?;
        let sz = usize::try_from(size_bytes).map_err(|_| super::invalid("symtab size cast"))?;
        let end = start.checked_add(sz).ok_or_else(|| super::invalid("symtab span overflow"))?;
        if end > exec_text.len() {
            return Err(super::invalid("npkg v3 symtab symbol extends past exec_text"));
        }
        let isa_raw =
            decode_npkg_nul_padded_ascii(&entry[80..80 + super::super::types::NPKG_SYM_ISA_MAX], "symtab isa")?;
        let isa = NpkgIsaProfile::parse_strict(isa_raw)
            .ok_or_else(|| super::invalid(format!("npkg v3 unsupported symtab ISA `{isa_raw}`")))?;
        if matches!(isa, NpkgIsaProfile::Aarch64Neon | NpkgIsaProfile::Riscv64)
            && (!start.is_multiple_of(4) || !sz.is_multiple_of(4))
        {
            return Err(super::invalid("npkg v3 aarch64/riscv64 symbol span is not 4-byte aligned"));
        }
        if !seen.insert((name, isa)) {
            return Err(super::invalid(format!("npkg v3 duplicate symtab entry `{name}` for ISA `{isa_raw}`")));
        }
        intervals.push((start, end, isa));
        symbols.push(NpkgParsedSymbol {
            exec_offset_bytes: start,
            size_bytes: sz,
            isa,
        });
    }

    intervals.sort_unstable_by_key(|&(start, end, _)| (start, end));
    let mut cursor = 0usize;
    let mut prev_isa: Option<NpkgIsaProfile> = None;
    for &(start, end, isa) in &intervals {
        if start < cursor {
            return Err(super::invalid("npkg v3 symtab contains overlapping exec_text intervals"));
        }
        let gap_isa = prev_isa.unwrap_or(isa);
        verify_npkg_exec_gap_padding(&exec_text[cursor..start], cursor, gap_isa)?;
        cursor = end;
        prev_isa = Some(isa);
    }
    if let Some(last_isa) = prev_isa {
        verify_npkg_exec_gap_padding(&exec_text[cursor..], cursor, last_isa)?;
    }
    debug_assert_eq!(symbols.len(), count);
    debug_assert!(cursor <= exec_text.len());
    Ok(symbols)
}
