#![cfg(test)]

fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
    let ehdr_size_bytes: usize = 64;
    let ehdr_u16_bytes: u16 = 64;
    let phent_size_bytes: usize = 56;
    let phent_u16_bytes: u16 = 56;
    let p_off_usize: usize = 4096;
    let p_offset_bytes: u64 = 4096;
    let p_vaddr: u64 = 0x40_1000;
    let mut elf = vec![0u8; p_off_usize + pf_x_code.len()];
    elf[0..4].copy_from_slice(b"\x7fELF");
    elf[4] = 2;
    elf[5] = 1;
    elf[6] = 1;
    elf[16..18].copy_from_slice(&2u16.to_le_bytes());
    elf[18..20].copy_from_slice(&e_machine.to_le_bytes());
    elf[20..24].copy_from_slice(&1u32.to_le_bytes());
    elf[24..32].copy_from_slice(&p_vaddr.to_le_bytes());
    elf[32..40].copy_from_slice(&(ehdr_size_bytes as u64).to_le_bytes());
    elf[52..54].copy_from_slice(&ehdr_u16_bytes.to_le_bytes());
    elf[54..56].copy_from_slice(&phent_u16_bytes.to_le_bytes());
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

    elf[p_off_usize..p_off_usize + pf_x_code.len()].copy_from_slice(pf_x_code);
    debug_assert_eq!(&elf[0..4], b"\x7fELF");
    debug_assert_eq!(elf.len(), p_off_usize + pf_x_code.len());
    elf
}

fn build_npkg_symtab_and_payload(x86_code: &[u8; 8], arm_code: &[u8; 8]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut exec_text = vec![0u8; 4096 + arm_code.len()];
    exec_text[0..x86_code.len()].copy_from_slice(x86_code);
    exec_text[4096..4096 + arm_code.len()].copy_from_slice(arm_code);

    let symtab_entry_size_bytes =
        usize::try_from(molten::daemon_core::NPKG_SYMTAB_ENTRY_SIZE).expect("NPKG_SYMTAB_ENTRY_SIZE fits in usize");
    let mut symtab = vec![0u8; 2 * symtab_entry_size_bytes];
    let e0 = &mut symtab[0..128];
    e0[0..6].copy_from_slice(b"k_main");
    e0[64..68].copy_from_slice(&0u32.to_le_bytes());
    let x86_code_len = u32::try_from(x86_code.len()).expect("x86 code length fits in u32");
    e0[68..72].copy_from_slice(&x86_code_len.to_le_bytes());
    e0[72..76].copy_from_slice(&64u32.to_le_bytes());
    e0[80..95].copy_from_slice(b"x86_64-baseline");
    let e1 = &mut symtab[128..256];
    e1[0..6].copy_from_slice(b"k_main");
    e1[64..68].copy_from_slice(&4096u32.to_le_bytes());
    let arm_code_len = u32::try_from(arm_code.len()).expect("arm code length fits in u32");
    e1[68..72].copy_from_slice(&arm_code_len.to_le_bytes());
    e1[72..76].copy_from_slice(&64u32.to_le_bytes());
    e1[80..92].copy_from_slice(b"aarch64-neon");

    let x86_elf = build_minimal_elf64(62, x86_code);
    let arm_elf = build_minimal_elf64(183, arm_code);
    let nfat_dir_end = molten::daemon_core::NFAT_HEADER_SIZE + 2 * molten::daemon_core::NFAT_RECORD_SIZE;
    let mut payload = vec![0u8; nfat_dir_end];
    payload[0..8].copy_from_slice(molten::daemon_core::NFAT_V1_MAGIC);
    payload[8..12].copy_from_slice(&2u32.to_le_bytes());
    let x86_off = payload.len() as u64;
    payload.extend_from_slice(&x86_elf);
    while !payload.len().is_multiple_of(8) {
        payload.push(0);
    }
    let arm_off = payload.len() as u64;
    payload.extend_from_slice(&arm_elf);
    let r0 = &mut payload[16..80];
    r0[0..4].copy_from_slice(&3u32.to_le_bytes());
    r0[8..16].copy_from_slice(&x86_off.to_le_bytes());
    r0[16..24].copy_from_slice(&(x86_elf.len() as u64).to_le_bytes());
    r0[32..64].copy_from_slice(blake3::hash(&x86_elf).as_bytes());
    let r1 = &mut payload[80..144];
    r1[0..4].copy_from_slice(&4u32.to_le_bytes());
    r1[8..16].copy_from_slice(&arm_off.to_le_bytes());
    r1[16..24].copy_from_slice(&(arm_elf.len() as u64).to_le_bytes());
    r1[32..64].copy_from_slice(blake3::hash(&arm_elf).as_bytes());
    debug_assert_eq!(symtab.len(), 2 * symtab_entry_size_bytes);
    debug_assert!(payload.len() >= nfat_dir_end);
    (symtab, payload, exec_text)
}

fn build_npkg_proof_table(entry_count: u32) -> Vec<u8> {
    let entry_count_usize = usize::try_from(entry_count).expect("entry_count fits in usize");
    let dir_end = molten::daemon_core::NPTB_HEADER_SIZE + entry_count_usize * molten::daemon_core::NPTB_ENTRY_SIZE;
    let mut proof_table = vec![0u8; dir_end];
    proof_table[0..8].copy_from_slice(molten::daemon_core::NPTB_V1_MAGIC);
    proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());
    for (idx_usize, idx) in (0..entry_count).enumerate() {
        while !proof_table.len().is_multiple_of(8) {
            proof_table.push(0);
        }
        let nld1_off = proof_table.len() as u64;
        let mut nld1 = vec![0u8; molten::daemon_core::NLD1_HEADER_SIZE + 8];
        nld1[0..4].copy_from_slice(molten::daemon_core::NLD1_MAGIC);
        nld1[4..6].copy_from_slice(&molten::daemon_core::NLD1_VERSION_V1.to_le_bytes());
        nld1[6..8].copy_from_slice(&0u16.to_le_bytes());
        nld1[8..40].copy_from_slice(&[0xab; 32]);
        nld1[40..44].copy_from_slice(&1u32.to_le_bytes());
        nld1[44..48].copy_from_slice(&1u32.to_le_bytes());
        nld1[96..100].copy_from_slice(&idx.to_le_bytes());
        nld1[100..104].copy_from_slice(&[0x01, 0x02, 0x03, 0x04]);
        let mut internal_h = blake3::Hasher::new();
        internal_h.update(molten::daemon_core::NLD1_DIGEST_DOMAIN);
        internal_h.update(&nld1[0..molten::daemon_core::NLD1_HEADER_PREFIX_BYTES]);
        internal_h.update(&nld1[molten::daemon_core::NLD1_HEADER_SIZE..]);
        nld1[molten::daemon_core::NLD1_HEADER_PREFIX_BYTES..molten::daemon_core::NLD1_HEADER_SIZE]
            .copy_from_slice(internal_h.finalize().as_bytes());
        let nld1_b3 = blake3::hash(&nld1);
        proof_table.extend_from_slice(&nld1);

        let rec_off = molten::daemon_core::NPTB_HEADER_SIZE + idx_usize * molten::daemon_core::NPTB_ENTRY_SIZE;
        let rec = &mut proof_table[rec_off..rec_off + molten::daemon_core::NPTB_ENTRY_SIZE];
        rec[128..160].copy_from_slice(nld1_b3.as_bytes());
        rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
        rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
        rec[184..188].copy_from_slice(&molten::daemon_core::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
        rec[188..192].copy_from_slice(&0u32.to_le_bytes());
    }
    debug_assert!(proof_table.len() >= dir_end);
    debug_assert_eq!(&proof_table[0..8], molten::daemon_core::NPTB_V1_MAGIC);
    proof_table
}

fn pad_to(bytes: &mut Vec<u8>, alignment: usize) {
    while !bytes.len().is_multiple_of(alignment) {
        bytes.push(0);
    }
}

struct ProofTableHeader<'a> {
    offset_bytes: u64,
    len_bytes: u64,
    entry_count: u32,
    blake3_digest: &'a blake3::Hash,
}

fn write_npkg_v3_proof_table_header(bytes: &mut [u8], header: &ProofTableHeader<'_>) -> blake3::Hash {
    let nptb_entry_size_bytes =
        u32::try_from(molten::daemon_core::NPTB_ENTRY_SIZE).expect("NPTB_ENTRY_SIZE fits in u32");
    bytes[512..520].copy_from_slice(&header.offset_bytes.to_le_bytes());
    bytes[520..528].copy_from_slice(&header.len_bytes.to_le_bytes());
    bytes[528..532].copy_from_slice(&header.entry_count.to_le_bytes());
    bytes[532..536].copy_from_slice(&nptb_entry_size_bytes.to_le_bytes());
    bytes[536..540].copy_from_slice(&molten::daemon_core::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
    bytes[540..544].copy_from_slice(&0u32.to_le_bytes());
    bytes[544..576].copy_from_slice(header.blake3_digest.as_bytes());
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(molten::daemon_core::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bytes[512..576]);
    ext_hasher.finalize()
}

fn sample_npkg_v3_bytes(tag: &[u8]) -> Vec<u8> {
    let entry_count: u32 = 2;
    let tag_hash = *blake3::hash(tag).as_bytes();
    let x86_code: [u8; 8] = [0xb8, tag_hash[0], tag_hash[1], 0x00, 0x00, 0xc3, 0x90, 0x90];
    let arm_code: [u8; 8] = [0x00, 0x00, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6];
    let (symtab, payload, exec_text) = build_npkg_symtab_and_payload(&x86_code, &arm_code);
    let metadata = format!("{{\"tag\":\"{}\"}}", hex::encode(&tag_hash[..8])).into_bytes();
    let proof_table = build_npkg_proof_table(entry_count);

    let mut bytes = vec![0u8; molten::daemon_core::NPKG_V3_HEADER_SIZE];
    let symtab_off = bytes.len() as u64;
    bytes.extend_from_slice(&symtab);
    pad_to(&mut bytes, 8);
    let metadata_off = bytes.len() as u64;
    bytes.extend_from_slice(&metadata);
    pad_to(&mut bytes, 4096);
    let payload_off = bytes.len() as u64;
    bytes.extend_from_slice(&payload);
    pad_to(&mut bytes, 4096);
    let exec_text_off = bytes.len() as u64;
    bytes.extend_from_slice(&exec_text);
    pad_to(&mut bytes, 8);
    let proof_table_offset_bytes = bytes.len() as u64;
    let proof_table_len = proof_table.len() as u64;
    let proof_table_blake3 = blake3::hash(&proof_table);
    bytes.extend_from_slice(&proof_table);

    let ext_hdr_blake3 = write_npkg_v3_proof_table_header(&mut bytes, &ProofTableHeader {
        offset_bytes: proof_table_offset_bytes,
        len_bytes: proof_table_len,
        entry_count,
        blake3_digest: &proof_table_blake3,
    });

    let flags = molten::daemon_core::NPKG_FLAG_HAS_EXEC_TEXT
        | molten::daemon_core::NPKG_FLAG_ELF_EXEC
        | molten::daemon_core::NPKG_FLAG_FAT_MULTI_ISA
        | molten::daemon_core::NPKG_FLAG_HAS_PROOF_TABLE;
    let payload_b3 = blake3::hash(&payload);
    let total_file_len = bytes.len() as u64;
    bytes[0..8].copy_from_slice(molten::daemon_core::NPKG_V3_MAGIC);
    bytes[8..12].copy_from_slice(&molten::daemon_core::NPKG_VERSION_V3.to_le_bytes());
    bytes[12..16].copy_from_slice(&flags.to_le_bytes());
    bytes[112..144].copy_from_slice(payload_b3.as_bytes());
    bytes[144..152].copy_from_slice(&symtab_off.to_le_bytes());
    bytes[152..156].copy_from_slice(&2u32.to_le_bytes());
    bytes[156..160].copy_from_slice(&molten::daemon_core::NPKG_SYMTAB_ENTRY_SIZE.to_le_bytes());
    bytes[160..168].copy_from_slice(&metadata_off.to_le_bytes());
    bytes[168..176].copy_from_slice(&(metadata.len() as u64).to_le_bytes());
    bytes[176..184].copy_from_slice(&payload_off.to_le_bytes());
    bytes[184..192].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes[192..200].copy_from_slice(&exec_text_off.to_le_bytes());
    bytes[200..208].copy_from_slice(&(exec_text.len() as u64).to_le_bytes());
    bytes[240..248].copy_from_slice(&total_file_len.to_le_bytes());
    bytes[248..256].copy_from_slice(&0u64.to_le_bytes());
    bytes[256..288].copy_from_slice(blake3::hash(&symtab).as_bytes());
    bytes[288..320].copy_from_slice(blake3::hash(&metadata).as_bytes());
    bytes[320..352].copy_from_slice(payload_b3.as_bytes());
    bytes[352..384].copy_from_slice(blake3::hash(&exec_text).as_bytes());
    bytes[448..480].copy_from_slice(ext_hdr_blake3.as_bytes());
    let header_blake3 = blake3::hash(&bytes[0..480]);
    bytes[480..512].copy_from_slice(header_blake3.as_bytes());
    debug_assert_eq!(&bytes[0..8], molten::daemon_core::NPKG_V3_MAGIC);
    debug_assert_eq!(bytes.len() as u64, total_file_len);
    bytes
}

pub(super) fn write_pins(ca_dir: &std::path::Path) -> Vec<u8> {
    std::fs::create_dir_all(ca_dir).expect("create ca dir");
    let bundle_name = "kernel-core-v3.npkg";
    let bundle_bytes = sample_npkg_v3_bytes(b"cli-fixture-kernel");
    std::fs::write(ca_dir.join(bundle_name), &bundle_bytes).expect("write fixture npkg");
    let pins = serde_json::json!({
        "schema": molten::daemon_core::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [
            {
                "filename": bundle_name,
                "blake3": blake3::hash(&bundle_bytes).to_hex().as_str(),
            }
        ],
        "kernels": [],
    });
    let bytes = serde_json::to_vec_pretty(&pins).expect("serialize pins");
    std::fs::write(ca_dir.join(molten::daemon_core::FLEET_TCB_PINS_FILE), &bytes).expect("write pins");
    debug_assert!(!bytes.is_empty());
    debug_assert!(ca_dir.join(molten::daemon_core::FLEET_TCB_PINS_FILE).exists());
    bytes
}
