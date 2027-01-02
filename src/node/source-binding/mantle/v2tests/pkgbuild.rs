//! Minimal ELF64, NFAT, NPTB, and `.npkg v3` test container builder for daemon v2 tests.

fn pad_to(buf: &mut Vec<u8>, align: usize) {
    let rem = buf.len().checked_rem(align).expect("alignment must be non-zero");
    if rem != 0 {
        buf.resize(buf.len() + (align - rem), 0);
    }
}

fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
    let ehdr_size_bytes: usize = 64;
    let phent_size_bytes: usize = 56;
    let p_offset_bytes: u64 = 4096;
    let p_vaddr: u64 = 0x40_1000;
    let mut elf = vec![0u8; 4096 + pf_x_code.len()];
    elf[0..4].copy_from_slice(b"\x7fELF");
    elf[4] = 2;
    elf[5] = 1;
    elf[6] = 1;
    elf[16..18].copy_from_slice(&2u16.to_le_bytes());
    elf[18..20].copy_from_slice(&e_machine.to_le_bytes());
    elf[20..24].copy_from_slice(&1u32.to_le_bytes());
    elf[24..32].copy_from_slice(&p_vaddr.to_le_bytes());
    elf[32..40].copy_from_slice(&(ehdr_size_bytes as u64).to_le_bytes());
    elf[52..54].copy_from_slice(&u16::try_from(ehdr_size_bytes).expect("ehdr_size").to_le_bytes());
    elf[54..56].copy_from_slice(&u16::try_from(phent_size_bytes).expect("phent_size").to_le_bytes());
    elf[56..58].copy_from_slice(&1u16.to_le_bytes());

    let ph = &mut elf[ehdr_size_bytes..ehdr_size_bytes + phent_size_bytes];
    ph[0..4].copy_from_slice(&1u32.to_le_bytes());
    ph[4..8].copy_from_slice(&(1u32 | 4u32).to_le_bytes());
    ph[8..16].copy_from_slice(&p_offset_bytes.to_le_bytes());
    ph[16..24].copy_from_slice(&p_vaddr.to_le_bytes());
    ph[24..32].copy_from_slice(&p_vaddr.to_le_bytes());
    ph[32..40].copy_from_slice(&(pf_x_code.len() as u64).to_le_bytes());
    ph[40..48].copy_from_slice(&(pf_x_code.len() as u64).to_le_bytes());
    ph[48..56].copy_from_slice(&4096u64.to_le_bytes());
    elf[4096..4096 + pf_x_code.len()].copy_from_slice(pf_x_code);
    debug_assert_eq!(&elf[0..4], b"\x7fELF");
    debug_assert_eq!(elf.len(), pf_x_code.len().saturating_add(4096));
    elf
}

fn build_dual_isa_symtab() -> Result<Vec<u8>, String> {
    let sym_entry_size_bytes =
        usize::try_from(super::super::super::types::NPKG_SYMTAB_ENTRY_SIZE).map_err(|_| String::from("symtab size"))?;
    let mut symtab = vec![0u8; 2 * sym_entry_size_bytes];
    {
        let e0 = &mut symtab[0..128];
        e0[0..6].copy_from_slice(b"k_main");
        e0[64..68].copy_from_slice(&0u32.to_le_bytes());
        e0[68..72].copy_from_slice(&8u32.to_le_bytes());
        e0[72..76].copy_from_slice(&64u32.to_le_bytes());
        e0[80..95].copy_from_slice(b"x86_64-baseline");
    }
    {
        let e1 = &mut symtab[128..256];
        e1[0..6].copy_from_slice(b"k_main");
        e1[64..68].copy_from_slice(&4096u32.to_le_bytes());
        e1[68..72].copy_from_slice(&8u32.to_le_bytes());
        e1[72..76].copy_from_slice(&64u32.to_le_bytes());
        e1[80..92].copy_from_slice(b"aarch64-neon");
    }
    debug_assert_eq!(symtab.len(), sym_entry_size_bytes.saturating_mul(2));
    debug_assert_eq!(&symtab[0..6], b"k_main");
    Ok(symtab)
}

fn build_dual_isa_nfat_payload(x86_code: &[u8], arm_code: &[u8]) -> Result<Vec<u8>, String> {
    let x86_elf = build_minimal_elf64(62, x86_code);
    let arm_elf = build_minimal_elf64(183, arm_code);
    let nfat_dir_end = super::super::super::types::NFAT_HEADER_SIZE + 2 * super::super::super::types::NFAT_RECORD_SIZE;
    let mut payload = vec![0u8; nfat_dir_end];
    payload[0..8].copy_from_slice(super::super::super::types::NFAT_V1_MAGIC);
    payload[8..12].copy_from_slice(&2u32.to_le_bytes());
    let x86_off = u64::try_from(payload.len()).map_err(|_| String::from("x86_off"))?;
    payload.extend_from_slice(&x86_elf);
    pad_to(&mut payload, 8);
    let arm_off = u64::try_from(payload.len()).map_err(|_| String::from("arm_off"))?;
    payload.extend_from_slice(&arm_elf);
    {
        let r0 = &mut payload[16..80];
        r0[0..4].copy_from_slice(&3u32.to_le_bytes());
        r0[8..16].copy_from_slice(&x86_off.to_le_bytes());
        r0[16..24].copy_from_slice(&(x86_elf.len() as u64).to_le_bytes());
        r0[32..64].copy_from_slice(blake3::hash(&x86_elf).as_bytes());
    }
    {
        let r1 = &mut payload[80..144];
        r1[0..4].copy_from_slice(&4u32.to_le_bytes());
        r1[8..16].copy_from_slice(&arm_off.to_le_bytes());
        r1[16..24].copy_from_slice(&(arm_elf.len() as u64).to_le_bytes());
        r1[32..64].copy_from_slice(blake3::hash(&arm_elf).as_bytes());
    }
    debug_assert_eq!(&payload[0..8], super::super::super::types::NFAT_V1_MAGIC);
    debug_assert!(arm_off > x86_off);
    Ok(payload)
}

fn build_v2_proof_table(entry_count: u32) -> Result<Vec<u8>, String> {
    let count_usize = usize::try_from(entry_count).map_err(|_| String::from("entry_count"))?;
    let dir_end =
        super::super::super::types::NPTB_HEADER_SIZE + count_usize * super::super::super::types::NPTB_ENTRY_SIZE;
    let mut proof_table =
        Vec::with_capacity(dir_end + count_usize * (super::super::super::types::NLD1_HEADER_SIZE + 16));
    proof_table.resize(dir_end, 0);
    proof_table[0..8].copy_from_slice(super::super::super::types::NPTB_V1_MAGIC);
    proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());
    for idx in 0..entry_count {
        pad_to(&mut proof_table, 8);
        let nld1_off = u64::try_from(proof_table.len()).map_err(|_| String::from("nld1_off"))?;
        let mut nld1 = vec![0u8; super::super::super::types::NLD1_HEADER_SIZE + 8];
        nld1[0..4].copy_from_slice(super::super::super::types::NLD1_MAGIC);
        nld1[4..6].copy_from_slice(&super::super::super::types::NLD1_VERSION_V1.to_le_bytes());
        nld1[8..40].copy_from_slice(&[0xab; 32]);
        nld1[40..44].copy_from_slice(&1u32.to_le_bytes());
        nld1[44..48].copy_from_slice(&1u32.to_le_bytes());
        nld1[96..100].copy_from_slice(&idx.to_le_bytes());
        nld1[100..104].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        let mut h = blake3::Hasher::new();
        h.update(super::super::super::types::NLD1_DIGEST_DOMAIN);
        h.update(&nld1[0..super::super::super::types::NLD1_HEADER_PREFIX_BYTES]);
        h.update(&nld1[super::super::super::types::NLD1_HEADER_SIZE..]);
        nld1[super::super::super::types::NLD1_HEADER_PREFIX_BYTES..super::super::super::types::NLD1_HEADER_SIZE]
            .copy_from_slice(h.finalize().as_bytes());
        let nld1_b3 = blake3::hash(&nld1);
        proof_table.extend_from_slice(&nld1);

        let idx_usize = usize::try_from(idx).map_err(|_| String::from("idx"))?;
        let rec_off =
            super::super::super::types::NPTB_HEADER_SIZE + idx_usize * super::super::super::types::NPTB_ENTRY_SIZE;
        let rec = &mut proof_table[rec_off..rec_off + super::super::super::types::NPTB_ENTRY_SIZE];
        rec[128..160].copy_from_slice(nld1_b3.as_bytes());
        rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
        rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
        rec[184..188].copy_from_slice(&super::super::super::types::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
    }
    debug_assert_eq!(&proof_table[0..8], super::super::super::types::NPTB_V1_MAGIC);
    debug_assert!(proof_table.len() >= dir_end);
    Ok(proof_table)
}

struct NpkgParts<'a> {
    symtab: &'a [u8],
    metadata: &'a [u8],
    payload: &'a [u8],
    exec_text: &'a [u8],
    proof_table: &'a [u8],
    entry_count: u32,
}

fn assemble_v2_npkg(parts: &NpkgParts<'_>) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0u8; super::super::super::types::NPKG_V3_HEADER_SIZE];
    let symtab_off = u64::try_from(bytes.len()).map_err(|_| String::from("symtab_off"))?;
    bytes.extend_from_slice(parts.symtab);
    pad_to(&mut bytes, 8);
    let metadata_off = u64::try_from(bytes.len()).map_err(|_| String::from("metadata_off"))?;
    bytes.extend_from_slice(parts.metadata);
    pad_to(&mut bytes, 4096);
    let payload_off = u64::try_from(bytes.len()).map_err(|_| String::from("payload_off"))?;
    bytes.extend_from_slice(parts.payload);
    pad_to(&mut bytes, 4096);
    let exec_text_off = u64::try_from(bytes.len()).map_err(|_| String::from("exec_text_off"))?;
    bytes.extend_from_slice(parts.exec_text);
    pad_to(&mut bytes, 8);
    let proof_table_offset_bytes = u64::try_from(bytes.len()).map_err(|_| String::from("proof_table_offset"))?;
    let proof_table_len = u64::try_from(parts.proof_table.len()).map_err(|_| String::from("proof_table_len"))?;
    bytes.extend_from_slice(parts.proof_table);

    let flags = super::super::super::types::NPKG_FLAG_HAS_EXEC_TEXT
        | super::super::super::types::NPKG_FLAG_ELF_EXEC
        | super::super::super::types::NPKG_FLAG_FAT_MULTI_ISA
        | super::super::super::types::NPKG_FLAG_HAS_PROOF_TABLE;
    bytes[0..8].copy_from_slice(super::super::super::types::NPKG_V3_MAGIC);
    bytes[8..12].copy_from_slice(&super::super::super::types::NPKG_VERSION_V3.to_le_bytes());
    bytes[12..16].copy_from_slice(&flags.to_le_bytes());
    let payload_b3 = blake3::hash(parts.payload);
    bytes[112..144].copy_from_slice(payload_b3.as_bytes());
    bytes[144..152].copy_from_slice(&symtab_off.to_le_bytes());
    bytes[152..156].copy_from_slice(&2u32.to_le_bytes());
    bytes[156..160].copy_from_slice(&super::super::super::types::NPKG_SYMTAB_ENTRY_SIZE.to_le_bytes());
    bytes[160..168].copy_from_slice(&metadata_off.to_le_bytes());
    bytes[168..176].copy_from_slice(&(parts.metadata.len() as u64).to_le_bytes());
    bytes[176..184].copy_from_slice(&payload_off.to_le_bytes());
    bytes[184..192].copy_from_slice(&(parts.payload.len() as u64).to_le_bytes());
    bytes[192..200].copy_from_slice(&exec_text_off.to_le_bytes());
    bytes[200..208].copy_from_slice(&(parts.exec_text.len() as u64).to_le_bytes());
    let total_file_len = u64::try_from(bytes.len()).map_err(|_| String::from("total_len"))?;
    bytes[240..248].copy_from_slice(&total_file_len.to_le_bytes());
    bytes[256..288].copy_from_slice(blake3::hash(parts.symtab).as_bytes());
    bytes[288..320].copy_from_slice(blake3::hash(parts.metadata).as_bytes());
    bytes[320..352].copy_from_slice(payload_b3.as_bytes());
    bytes[352..384].copy_from_slice(blake3::hash(parts.exec_text).as_bytes());
    bytes[512..520].copy_from_slice(&proof_table_offset_bytes.to_le_bytes());
    bytes[520..528].copy_from_slice(&proof_table_len.to_le_bytes());
    bytes[528..532].copy_from_slice(&parts.entry_count.to_le_bytes());
    bytes[532..536].copy_from_slice(&256u32.to_le_bytes());
    bytes[536..540].copy_from_slice(&super::super::super::types::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());

    let table_start = usize::try_from(proof_table_offset_bytes).map_err(|_| String::from("table_start"))?;
    let table_len = usize::try_from(proof_table_len).map_err(|_| String::from("table_len"))?;
    let table_hash = blake3::hash(&bytes[table_start..table_start + table_len]);
    bytes[544..576].copy_from_slice(table_hash.as_bytes());
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::super::super::types::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bytes[512..576]);
    bytes[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let hdr_hash = blake3::hash(&bytes[0..480]);
    bytes[480..512].copy_from_slice(hdr_hash.as_bytes());
    debug_assert_eq!(&bytes[0..8], super::super::super::types::NPKG_V3_MAGIC);
    debug_assert_eq!(bytes.len() as u64, total_file_len);
    Ok(bytes)
}

pub(super) fn build_valid_v2_npkg(payload_tag: &[u8], entry_count: u32) -> Result<Vec<u8>, String> {
    let tag_hash = *blake3::hash(payload_tag).as_bytes();
    let x86_code: [u8; 8] = [0xb8, tag_hash[0], tag_hash[1], 0x00, 0x00, 0xc3, 0x90, 0x90];
    let arm_code: [u8; 8] = [0x00, 0x00, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6];
    let mut exec_text = vec![0u8; 4096 + arm_code.len()];
    exec_text[0..x86_code.len()].copy_from_slice(&x86_code);
    exec_text[4096..4096 + arm_code.len()].copy_from_slice(&arm_code);
    let symtab = build_dual_isa_symtab()?;
    let payload = build_dual_isa_nfat_payload(&x86_code, &arm_code)?;
    let metadata = format!("{{\"tag\":\"{}\"}}", hex::encode(&tag_hash[..8])).into_bytes();
    let proof_table = build_v2_proof_table(entry_count)?;
    debug_assert!(!payload.is_empty());
    debug_assert!(!proof_table.is_empty());
    assemble_v2_npkg(&NpkgParts {
        symtab: &symtab,
        metadata: &metadata,
        payload: &payload,
        exec_text: &exec_text,
        proof_table: &proof_table,
        entry_count,
    })
}
