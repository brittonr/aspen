//! Minimal ELF64, NFAT, NPTB, and `.npkg v3` test container builder for Mantle tests.

pub(super) fn seal_nld1_internal_digest(nld1: &mut [u8]) {
    let mut h = blake3::Hasher::new();
    h.update(super::super::crown::NLD1_DIGEST_DOMAIN);
    h.update(&nld1[0..super::super::crown::NLD1_HEADER_PREFIX_BYTES]);
    h.update(&nld1[super::super::crown::NLD1_HEADER_SIZE..]);
    nld1[super::super::crown::NLD1_HEADER_PREFIX_BYTES..super::super::crown::NLD1_HEADER_SIZE]
        .copy_from_slice(h.finalize().as_bytes());
}

fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
    let ehdr_size_bytes: usize = 64;
    let phent_size_bytes: usize = 56;
    let p_offset_idx_bytes: usize = 4096;
    let p_offset_bytes: u64 = 4096;
    let p_vaddr: u64 = 0x40_1000;
    let mut elf = vec![0u8; p_offset_idx_bytes + pf_x_code.len()];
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

    elf[p_offset_idx_bytes..p_offset_idx_bytes + pf_x_code.len()].copy_from_slice(pf_x_code);
    debug_assert_eq!(&elf[0..4], b"\x7fELF");
    debug_assert_eq!(elf.len(), p_offset_idx_bytes.saturating_add(pf_x_code.len()));
    elf
}

struct DualIsaLengths {
    x86_len: u32,
    arm_len: u32,
}

fn build_dual_isa_symtab(lengths: DualIsaLengths) -> Vec<u8> {
    let symtab_entry_size_bytes =
        usize::try_from(super::super::crown::NPKG_SYMTAB_ENTRY_SIZE).expect("symtab entry size");
    let mut symtab = vec![0u8; 2 * symtab_entry_size_bytes];
    {
        let e0 = &mut symtab[0..128];
        e0[0..6].copy_from_slice(b"k_main");
        e0[64..68].copy_from_slice(&0u32.to_le_bytes());
        e0[68..72].copy_from_slice(&lengths.x86_len.to_le_bytes());
        e0[72..76].copy_from_slice(&64u32.to_le_bytes());
        e0[80..95].copy_from_slice(b"x86_64-baseline");
    }
    {
        let e1 = &mut symtab[128..256];
        e1[0..6].copy_from_slice(b"k_main");
        e1[64..68].copy_from_slice(&4096u32.to_le_bytes());
        e1[68..72].copy_from_slice(&lengths.arm_len.to_le_bytes());
        e1[72..76].copy_from_slice(&64u32.to_le_bytes());
        e1[80..92].copy_from_slice(b"aarch64-neon");
    }
    debug_assert_eq!(symtab.len(), symtab_entry_size_bytes.saturating_mul(2));
    debug_assert_eq!(&symtab[0..6], b"k_main");
    symtab
}

fn build_nfat_payload(x86_code: &[u8], arm_code: &[u8]) -> Vec<u8> {
    let x86_elf = build_minimal_elf64(62, x86_code);
    let arm_elf = build_minimal_elf64(183, arm_code);
    let nfat_dir_end = super::super::crown::NFAT_HEADER_SIZE + 2 * super::super::crown::NFAT_RECORD_SIZE;
    let mut payload = vec![0u8; nfat_dir_end];
    payload[0..8].copy_from_slice(super::super::crown::NFAT_V1_MAGIC);
    payload[8..12].copy_from_slice(&2u32.to_le_bytes());
    let x86_off = payload.len() as u64;
    payload.extend_from_slice(&x86_elf);
    while !payload.len().is_multiple_of(8) {
        payload.push(0);
    }
    let arm_off = payload.len() as u64;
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
    debug_assert_eq!(&payload[0..8], super::super::crown::NFAT_V1_MAGIC);
    debug_assert!(arm_off > x86_off);
    payload
}

fn build_proof_table(entry_count: u32) -> Vec<u8> {
    let dir_end = super::super::crown::NPTB_HEADER_SIZE
        + usize::try_from(entry_count).expect("entry_count") * super::super::crown::NPTB_ENTRY_SIZE;
    let mut proof_table = vec![0u8; dir_end];
    proof_table[0..8].copy_from_slice(super::super::crown::NPTB_V1_MAGIC);
    proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());
    for idx in 0..entry_count {
        while !proof_table.len().is_multiple_of(8) {
            proof_table.push(0);
        }
        let nld1_off = proof_table.len() as u64;
        let mut nld1 = vec![0u8; super::super::crown::NLD1_HEADER_SIZE + 8];
        nld1[0..4].copy_from_slice(super::super::crown::NLD1_MAGIC);
        nld1[4..6].copy_from_slice(&super::super::crown::NLD1_VERSION_V1.to_le_bytes());
        nld1[6..8].copy_from_slice(&0u16.to_le_bytes());
        nld1[8..40].copy_from_slice(&[0xab; 32]);
        nld1[40..44].copy_from_slice(&1u32.to_le_bytes());
        nld1[44..48].copy_from_slice(&1u32.to_le_bytes());
        nld1[96..100].copy_from_slice(&idx.to_le_bytes());
        nld1[100..104].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        seal_nld1_internal_digest(&mut nld1);
        let nld1_b3 = blake3::hash(&nld1);
        proof_table.extend_from_slice(&nld1);

        let rec_off = super::super::crown::NPTB_HEADER_SIZE
            + usize::try_from(idx).expect("idx") * super::super::crown::NPTB_ENTRY_SIZE;
        let rec = &mut proof_table[rec_off..rec_off + super::super::crown::NPTB_ENTRY_SIZE];
        rec[128..160].copy_from_slice(nld1_b3.as_bytes());
        rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
        rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
        rec[184..188].copy_from_slice(&super::super::crown::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
        rec[188..192].copy_from_slice(&0u32.to_le_bytes());
    }
    debug_assert_eq!(&proof_table[0..8], super::super::crown::NPTB_V1_MAGIC);
    debug_assert!(proof_table.len() >= dir_end);
    proof_table
}

struct NpkgV3Parts<'a> {
    symtab: &'a [u8],
    metadata: &'a [u8],
    payload: &'a [u8],
    exec_text: &'a [u8],
    proof_table: &'a [u8],
    entry_count: u32,
}

fn assemble_npkg_v3(parts: &NpkgV3Parts<'_>) -> Vec<u8> {
    let mut bytes = vec![0u8; super::super::crown::NPKG_V3_HEADER_SIZE];
    let symtab_off = bytes.len() as u64;
    bytes.extend_from_slice(parts.symtab);
    while !bytes.len().is_multiple_of(8) {
        bytes.push(0);
    }
    let metadata_off = bytes.len() as u64;
    bytes.extend_from_slice(parts.metadata);
    while !bytes.len().is_multiple_of(4096) {
        bytes.push(0);
    }
    let payload_off = bytes.len() as u64;
    bytes.extend_from_slice(parts.payload);
    while !bytes.len().is_multiple_of(4096) {
        bytes.push(0);
    }
    let exec_text_off = bytes.len() as u64;
    bytes.extend_from_slice(parts.exec_text);
    while !bytes.len().is_multiple_of(8) {
        bytes.push(0);
    }
    let proof_table_offset_bytes = bytes.len() as u64;
    let proof_table_len = parts.proof_table.len() as u64;
    bytes.extend_from_slice(parts.proof_table);

    let flags = super::super::crown::NPKG_FLAG_HAS_EXEC_TEXT
        | super::super::crown::NPKG_FLAG_ELF_EXEC
        | super::super::crown::NPKG_FLAG_FAT_MULTI_ISA
        | super::super::crown::NPKG_FLAG_HAS_PROOF_TABLE;
    bytes[0..8].copy_from_slice(super::super::crown::NPKG_V3_MAGIC);
    bytes[8..12].copy_from_slice(&super::super::crown::NPKG_VERSION_V3.to_le_bytes());
    bytes[12..16].copy_from_slice(&flags.to_le_bytes());
    let payload_b3 = blake3::hash(parts.payload);
    bytes[112..144].copy_from_slice(payload_b3.as_bytes());
    bytes[144..152].copy_from_slice(&symtab_off.to_le_bytes());
    bytes[152..156].copy_from_slice(&2u32.to_le_bytes());
    bytes[156..160].copy_from_slice(&super::super::crown::NPKG_SYMTAB_ENTRY_SIZE.to_le_bytes());
    bytes[160..168].copy_from_slice(&metadata_off.to_le_bytes());
    bytes[168..176].copy_from_slice(&(parts.metadata.len() as u64).to_le_bytes());
    bytes[176..184].copy_from_slice(&payload_off.to_le_bytes());
    bytes[184..192].copy_from_slice(&(parts.payload.len() as u64).to_le_bytes());
    bytes[192..200].copy_from_slice(&exec_text_off.to_le_bytes());
    bytes[200..208].copy_from_slice(&(parts.exec_text.len() as u64).to_le_bytes());
    let total_file_len = bytes.len() as u64;
    bytes[240..248].copy_from_slice(&total_file_len.to_le_bytes());
    bytes[248..256].copy_from_slice(&0u64.to_le_bytes());
    bytes[256..288].copy_from_slice(blake3::hash(parts.symtab).as_bytes());
    bytes[288..320].copy_from_slice(blake3::hash(parts.metadata).as_bytes());
    bytes[320..352].copy_from_slice(payload_b3.as_bytes());
    bytes[352..384].copy_from_slice(blake3::hash(parts.exec_text).as_bytes());
    bytes[512..520].copy_from_slice(&proof_table_offset_bytes.to_le_bytes());
    bytes[520..528].copy_from_slice(&proof_table_len.to_le_bytes());
    bytes[528..532].copy_from_slice(&parts.entry_count.to_le_bytes());
    bytes[532..536]
        .copy_from_slice(&u32::try_from(super::super::crown::NPTB_ENTRY_SIZE).expect("nptb entry size").to_le_bytes());
    bytes[536..540].copy_from_slice(&super::super::crown::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
    bytes[540..544].copy_from_slice(&0u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bytes);
    debug_assert_eq!(&bytes[0..8], super::super::crown::NPKG_V3_MAGIC);
    debug_assert_eq!(bytes.len() as u64, total_file_len);
    bytes
}

pub(super) fn build_valid_npkg_v3(payload_tag: &[u8], entry_count: u32) -> Vec<u8> {
    let tag_hash = *blake3::hash(payload_tag).as_bytes();
    let x86_code: [u8; 8] = [0xb8, tag_hash[0], tag_hash[1], 0x00, 0x00, 0xc3, 0x90, 0x90];
    let arm_code: [u8; 8] = [0x00, 0x00, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6];
    let mut exec_text = vec![0u8; 4096 + arm_code.len()];
    exec_text[0..x86_code.len()].copy_from_slice(&x86_code);
    exec_text[4096..4096 + arm_code.len()].copy_from_slice(&arm_code);
    let symtab = build_dual_isa_symtab(DualIsaLengths {
        x86_len: u32::try_from(x86_code.len()).expect("x86 len"),
        arm_len: u32::try_from(arm_code.len()).expect("arm len"),
    });
    let payload = build_nfat_payload(&x86_code, &arm_code);
    let metadata = format!("{{\"tag\":\"{}\"}}", hex::encode(&tag_hash[..8])).into_bytes();
    let proof_table = build_proof_table(entry_count);
    debug_assert!(!payload.is_empty());
    debug_assert!(!proof_table.is_empty());
    assemble_npkg_v3(&NpkgV3Parts {
        symtab: &symtab,
        metadata: &metadata,
        payload: &payload,
        exec_text: &exec_text,
        proof_table: &proof_table,
        entry_count,
    })
}

pub(super) fn reseal_npkg_v3_headers(bytes: &mut [u8]) {
    let table_offset_bytes = usize::try_from(u64::from_le_bytes(bytes[512..520].try_into().expect("offset")))
        .expect("table_offset fits usize");
    let table_len =
        usize::try_from(u64::from_le_bytes(bytes[520..528].try_into().expect("len"))).expect("table_len fits usize");
    if table_offset_bytes + table_len <= bytes.len() {
        let table_hash = blake3::hash(&bytes[table_offset_bytes..table_offset_bytes + table_len]);
        bytes[544..576].copy_from_slice(table_hash.as_bytes());
    }
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::super::crown::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bytes[512..576]);
    bytes[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let hdr_hash = blake3::hash(&bytes[0..480]);
    bytes[480..512].copy_from_slice(hdr_hash.as_bytes());
}
