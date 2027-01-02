//! ELF64 header, W^X `PT_LOAD` geometry, and `PF_X` text extraction for `.npkg v3`.

pub(super) const ELF_MAGIC: [u8; 4] = *b"\x7fELF";
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const EV_CURRENT: u8 = 1;
const ET_EXEC: u16 = 2;
const ET_DYN: u16 = 3;
pub(super) const EM_X86_64: u16 = 62;
pub(super) const EM_AARCH64: u16 = 183;
pub(super) const EM_RISCV: u16 = 243;
const ELF64_EHDR_SIZE: u16 = 64;
const ELF64_PHENTSIZE: u16 = 56;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_TLS: u32 = 7;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;

struct HeaderInfo {
    e_entry: u64,
    phoff: usize,
    e_phnum: usize,
    len_u64: u64,
}

fn parse_header(
    elf: &[u8],
    expected_e_machine: u16,
    isa: super::symbols::NpkgIsaProfile,
) -> crate::failures::Result<HeaderInfo> {
    if elf.len() < usize::from(ELF64_EHDR_SIZE) {
        return Err(super::invalid("npkg v3 ELF64 slice truncated below 64-byte header"));
    }
    let is_elf64_le = elf[0..4] == ELF_MAGIC && elf[4] == ELFCLASS64 && elf[5] == ELFDATA2LSB;
    if !is_elf64_le || elf[6] != EV_CURRENT {
        return Err(super::invalid("npkg v3 ELF64 slice invalid e_ident (requires 64-bit little-endian ELF)"));
    }
    let e_type = super::super::verify::read_u16_le(elf, 16, "ELF64 e_type")?;
    if e_type != ET_EXEC && e_type != ET_DYN {
        return Err(super::invalid(format!("npkg v3 ELF64 unsupported e_type {e_type}")));
    }
    let e_machine = super::super::verify::read_u16_le(elf, 18, "ELF64 e_machine")?;
    if e_machine != expected_e_machine {
        return Err(super::invalid(format!(
            "npkg v3 ELF64 e_machine {e_machine} mismatches expected {expected_e_machine}"
        )));
    }
    let e_version = super::super::verify::read_u32_le(elf, 20, "ELF64 e_version")?;
    if e_version != u32::from(EV_CURRENT) {
        return Err(super::invalid("npkg v3 ELF64 invalid e_version"));
    }
    let e_entry = super::super::verify::read_u64_le(elf, 24, "ELF64 e_entry")?;
    if matches!(isa, super::symbols::NpkgIsaProfile::Aarch64Neon | super::symbols::NpkgIsaProfile::Riscv64)
        && !e_entry.is_multiple_of(4)
    {
        return Err(super::invalid("npkg v3 ELF64 entry point is not 4-byte aligned"));
    }
    let e_phoff = super::super::verify::read_u64_le(elf, 32, "ELF64 e_phoff")?;
    let e_ehsize = super::super::verify::read_u16_le(elf, 52, "ELF64 e_ehsize")?;
    let e_phentsize = super::super::verify::read_u16_le(elf, 54, "ELF64 e_phentsize")?;
    let e_phnum = super::super::verify::read_u16_le(elf, 56, "ELF64 e_phnum")?;
    let is_valid_sizes = e_ehsize == ELF64_EHDR_SIZE && e_phentsize == ELF64_PHENTSIZE;
    let is_valid_table = e_phnum != 0 && e_phoff >= u64::from(ELF64_EHDR_SIZE);
    if !is_valid_sizes || !is_valid_table {
        return Err(super::invalid("npkg v3 ELF64 invalid program header table geometry"));
    }
    let len_u64 = u64::try_from(elf.len()).map_err(|_| super::invalid("ELF64 size overflow"))?;
    let ph_table_end = e_phoff
        .checked_add(
            u64::from(e_phnum)
                .checked_mul(u64::from(ELF64_PHENTSIZE))
                .ok_or_else(|| super::invalid("ELF64 phdr table size overflow"))?,
        )
        .ok_or_else(|| super::invalid("ELF64 phdr table end overflow"))?;
    if ph_table_end > len_u64 {
        return Err(super::invalid("npkg v3 ELF64 program header table extends past EOF"));
    }
    let phoff = usize::try_from(e_phoff).map_err(|_| super::invalid("ELF64 phoff cast"))?;
    debug_assert!(ph_table_end <= len_u64);
    debug_assert!(e_phnum > 0);
    Ok(HeaderInfo {
        e_entry,
        phoff,
        e_phnum: usize::from(e_phnum),
        len_u64,
    })
}

struct PhdrScan {
    pf_x_bytes: Vec<u8>,
    pf_x_count: usize,
    is_entry_in_pf_x: bool,
    load_vaddrs: Vec<(u64, u64)>,
}

fn scan_pt_load(elf: &[u8], header: &HeaderInfo, base: usize, scan: &mut PhdrScan) -> crate::failures::Result<()> {
    let p_flags = super::super::verify::read_u32_le(elf, base.saturating_add(4), "ELF64 p_flags")?;
    if (p_flags & (PF_W | PF_X)) == (PF_W | PF_X) {
        return Err(super::invalid("npkg v3 ELF64 W^X violation: PT_LOAD has both PF_W and PF_X"));
    }
    let p_offset_bytes = super::super::verify::read_u64_le(elf, base.saturating_add(8), "ELF64 p_offset")?;
    let p_vaddr = super::super::verify::read_u64_le(elf, base.saturating_add(16), "ELF64 p_vaddr")?;
    let p_filesz = super::super::verify::read_u64_le(elf, base.saturating_add(32), "ELF64 p_filesz")?;
    let p_memsz = super::super::verify::read_u64_le(elf, base.saturating_add(40), "ELF64 p_memsz")?;
    let p_align = super::super::verify::read_u64_le(elf, base.saturating_add(48), "ELF64 p_align")?;
    let is_exec = (p_flags & PF_X) != 0;
    if p_filesz > p_memsz || (is_exec && (p_filesz != p_memsz || p_filesz == 0)) {
        return Err(super::invalid("npkg v3 ELF64 PT_LOAD(PF_X) must have non-zero p_filesz == p_memsz"));
    }
    let file_end = p_offset_bytes.checked_add(p_filesz).ok_or_else(|| super::invalid("ELF64 file range overflow"))?;
    if file_end > header.len_u64 {
        return Err(super::invalid("npkg v3 ELF64 PT_LOAD extends past EOF"));
    }
    let vaddr_end = p_vaddr.checked_add(p_memsz).ok_or_else(|| super::invalid("ELF64 vaddr range overflow"))?;
    if p_align > 1
        && (!p_align.is_power_of_two() || p_offset_bytes.checked_rem(p_align) != p_vaddr.checked_rem(p_align))
    {
        return Err(super::invalid("npkg v3 ELF64 PT_LOAD alignment mismatch"));
    }
    if (p_offset_bytes % super::super::types::NPKG_PAGE_SIZE) != (p_vaddr % super::super::types::NPKG_PAGE_SIZE) {
        return Err(super::invalid("npkg v3 ELF64 PT_LOAD page offset mismatch"));
    }
    scan.load_vaddrs.push((p_vaddr, vaddr_end));
    if is_exec {
        scan.pf_x_count = scan.pf_x_count.saturating_add(1);
        if header.e_entry != 0 && header.e_entry >= p_vaddr && header.e_entry < vaddr_end {
            scan.is_entry_in_pf_x = true;
        }
        let start = usize::try_from(p_offset_bytes).map_err(|_| super::invalid("ELF64 p_offset cast"))?;
        let end = usize::try_from(file_end).map_err(|_| super::invalid("ELF64 file_end cast"))?;
        scan.pf_x_bytes
            .extend_from_slice(elf.get(start..end).ok_or_else(|| super::invalid("ELF64 PF_X slice out of bounds"))?);
    }
    debug_assert!(file_end <= header.len_u64);
    debug_assert!(p_filesz <= p_memsz);
    Ok(())
}

pub(super) fn validate_elf64_and_extract_pf_x(
    elf: &[u8],
    expected_e_machine: u16,
    isa: super::symbols::NpkgIsaProfile,
) -> crate::failures::Result<Vec<u8>> {
    let header = parse_header(elf, expected_e_machine, isa)?;
    let phent = usize::from(ELF64_PHENTSIZE);
    let mut scan = PhdrScan {
        pf_x_bytes: Vec::new(),
        pf_x_count: 0,
        is_entry_in_pf_x: false,
        load_vaddrs: Vec::with_capacity(header.e_phnum),
    };
    for idx in 0..header.e_phnum {
        let base = header.phoff.saturating_add(idx.saturating_mul(phent));
        let p_type = super::super::verify::read_u32_le(elf, base, "ELF64 p_type")?;
        let p_flags = super::super::verify::read_u32_le(elf, base.saturating_add(4), "ELF64 p_flags")?;
        if p_type == PT_INTERP || p_type == PT_TLS || p_type == PT_DYNAMIC {
            return Err(super::invalid("npkg v3 ELF64 forbids PT_INTERP, PT_TLS, and PT_DYNAMIC segments"));
        }
        if p_type == PT_GNU_STACK && (p_flags & PF_X) != 0 {
            return Err(super::invalid("npkg v3 ELF64 forbids executable PT_GNU_STACK"));
        }
        if p_type == PT_LOAD {
            scan_pt_load(elf, &header, base, &mut scan)?;
        }
    }
    scan.load_vaddrs.sort_unstable();
    for pair in scan.load_vaddrs.windows(2) {
        if let [prev, curr] = pair
            && prev.1 > curr.0
        {
            return Err(super::invalid("npkg v3 ELF64 PT_LOAD segments overlap in virtual memory"));
        }
    }
    if scan.pf_x_count != 1 || scan.pf_x_bytes.is_empty() {
        return Err(super::invalid(format!(
            "npkg v3 ELF64 must contain exactly 1 non-empty PT_LOAD(PF_X) segment, found {}",
            scan.pf_x_count
        )));
    }
    if header.e_entry != 0 && !scan.is_entry_in_pf_x {
        return Err(super::invalid("npkg v3 ELF64 e_entry lies outside PT_LOAD(PF_X)"));
    }
    debug_assert_eq!(scan.pf_x_count, 1);
    debug_assert!(!scan.pf_x_bytes.is_empty());
    Ok(scan.pf_x_bytes)
}
