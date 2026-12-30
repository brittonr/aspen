//! Positive and fail-closed negative tests for `molten-node-source-trust-v2-mantle`.

#[path = "mantle_admission.rs"]
mod gating;
#[path = "mantle_tamper.rs"]
mod mutcases;
#[path = "mantle_pins.rs"]
mod pincases;
#[path = "mantle_npkg.rs"]
mod pkgcases;

const NIX_BIN_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-0.1.0/bin/molten";
const NIX_CA_DIR: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-noble-fleet-tcb-0.1.0";
const MANTLE_BIN_PATH: &str = "/mantle/store/cccccccccccccccccccccccccccccccc-molten-0.1.0/bin/molten";
const MANTLE_CA_DIR: &str = "/mantle/store/dddddddddddddddddddddddddddddddd-noble-fleet-tcb-0.1.0";

const FIXTURE_BUNDLES: [&str; 2] = ["noble-core-x86_64-aarch64.npkg", "noble-crypto-x86_64-aarch64.npkg"];

struct MappedMantleFs {
    dirs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    bins: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
}

impl super::crown::MantleFs for MappedMantleFs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        let actual = self.dirs.get(path).ok_or_else(|| super::invalid("unmapped test CA dir"))?;
        cap_std::fs::Dir::open_ambient_dir(actual, cap_std::ambient_authority()).map_err(crate::failures::Failure::from)
    }

    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
        let actual = self.bins.get(path).ok_or_else(|| super::invalid("unmapped test binary"))?;
        let file = std::fs::File::open(actual).map_err(crate::failures::Failure::from)?;
        super::measure::hash_regular_file(file, super::measure::MAX_EXECUTABLE_BYTES)
    }
}

fn seal_nld1_internal_digest(nld1: &mut [u8]) {
    let mut h = blake3::Hasher::new();
    h.update(super::crown::NLD1_DIGEST_DOMAIN);
    h.update(&nld1[0..super::crown::NLD1_HEADER_PREFIX_BYTES]);
    h.update(&nld1[super::crown::NLD1_HEADER_SIZE..]);
    nld1[super::crown::NLD1_HEADER_PREFIX_BYTES..super::crown::NLD1_HEADER_SIZE]
        .copy_from_slice(h.finalize().as_bytes());
}

fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
    let ehdr_size: usize = 64;
    let phent_size: usize = 56;
    let p_offset_usize: usize = 4096;
    let p_offset: u64 = 4096;
    let p_vaddr: u64 = 0x40_1000;
    let mut elf = vec![0u8; p_offset_usize + pf_x_code.len()];
    elf[0..4].copy_from_slice(b"\x7fELF");
    elf[4] = 2; // ELFCLASS64
    elf[5] = 1; // ELFDATA2LSB
    elf[6] = 1; // EV_CURRENT
    elf[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    elf[18..20].copy_from_slice(&e_machine.to_le_bytes());
    elf[20..24].copy_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
    elf[24..32].copy_from_slice(&p_vaddr.to_le_bytes()); // e_entry
    elf[32..40].copy_from_slice(&(ehdr_size as u64).to_le_bytes()); // e_phoff
    elf[52..54].copy_from_slice(&(ehdr_size as u16).to_le_bytes()); // e_ehsize
    elf[54..56].copy_from_slice(&(phent_size as u16).to_le_bytes()); // e_phentsize
    elf[56..58].copy_from_slice(&1u16.to_le_bytes()); // e_phnum

    let ph = &mut elf[ehdr_size..ehdr_size + phent_size];
    ph[0..4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
    ph[4..8].copy_from_slice(&(1u32 | 4u32).to_le_bytes()); // PF_X | PF_R
    ph[8..16].copy_from_slice(&p_offset.to_le_bytes());
    ph[16..24].copy_from_slice(&p_vaddr.to_le_bytes());
    ph[24..32].copy_from_slice(&p_vaddr.to_le_bytes());
    ph[32..40].copy_from_slice(&(pf_x_code.len() as u64).to_le_bytes());
    ph[40..48].copy_from_slice(&(pf_x_code.len() as u64).to_le_bytes());
    ph[48..56].copy_from_slice(&4096u64.to_le_bytes());

    elf[p_offset_usize..p_offset_usize + pf_x_code.len()].copy_from_slice(pf_x_code);
    elf
}

fn build_valid_npkg_v3(payload_tag: &[u8], entry_count: u32) -> Vec<u8> {
    let tag_hash = *blake3::hash(payload_tag).as_bytes();
    let x86_code: [u8; 8] = [0xb8, tag_hash[0], tag_hash[1], 0x00, 0x00, 0xc3, 0x90, 0x90];
    let arm_code: [u8; 8] = [0x00, 0x00, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6];

    // Layout exec_text with x86_64 code at offset 0 (padded to 4096B page boundary with NOPs/0s)
    // and aarch64 code at offset 4096 (cross-ISA page alignment).
    let mut exec_text = vec![0u8; 4096 + arm_code.len()];
    exec_text[0..x86_code.len()].copy_from_slice(&x86_code);
    exec_text[4096..4096 + arm_code.len()].copy_from_slice(&arm_code);

    // Symtab: 2 entries (x86_64-baseline + aarch64-neon).
    let sym_count: u32 = 2;
    let symtab_entry_size = usize::try_from(super::crown::NPKG_SYMTAB_ENTRY_SIZE).expect("symtab entry size");
    let mut symtab = vec![0u8; usize::try_from(sym_count).expect("sym_count") * symtab_entry_size];
    {
        let e0 = &mut symtab[0..128];
        e0[0..6].copy_from_slice(b"k_main");
        e0[64..68].copy_from_slice(&0u32.to_le_bytes());
        e0[68..72].copy_from_slice(&(x86_code.len() as u32).to_le_bytes());
        e0[72..76].copy_from_slice(&64u32.to_le_bytes());
        e0[80..95].copy_from_slice(b"x86_64-baseline");
    }
    {
        let e1 = &mut symtab[128..256];
        e1[0..6].copy_from_slice(b"k_main");
        e1[64..68].copy_from_slice(&4096u32.to_le_bytes());
        e1[68..72].copy_from_slice(&(arm_code.len() as u32).to_le_bytes());
        e1[72..76].copy_from_slice(&64u32.to_le_bytes());
        e1[80..92].copy_from_slice(b"aarch64-neon");
    }

    // NFAT multi-ISA payload with 2 bound ELF64 slices (EM_X86_64=62, EM_AARCH64=183).
    let x86_elf = build_minimal_elf64(62, &x86_code);
    let arm_elf = build_minimal_elf64(183, &arm_code);
    let nfat_dir_end = super::crown::NFAT_HEADER_SIZE + 2 * super::crown::NFAT_RECORD_SIZE;
    let mut payload = vec![0u8; nfat_dir_end];
    payload[0..8].copy_from_slice(super::crown::NFAT_V1_MAGIC);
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
        r0[0..4].copy_from_slice(&3u32.to_le_bytes()); // x86_64-baseline
        r0[8..16].copy_from_slice(&x86_off.to_le_bytes());
        r0[16..24].copy_from_slice(&(x86_elf.len() as u64).to_le_bytes());
        r0[32..64].copy_from_slice(blake3::hash(&x86_elf).as_bytes());
    }
    {
        let r1 = &mut payload[80..144];
        r1[0..4].copy_from_slice(&4u32.to_le_bytes()); // aarch64-neon
        r1[8..16].copy_from_slice(&arm_off.to_le_bytes());
        r1[16..24].copy_from_slice(&(arm_elf.len() as u64).to_le_bytes());
        r1[32..64].copy_from_slice(blake3::hash(&arm_elf).as_bytes());
    }

    let metadata = format!("{{\"tag\":\"{}\"}}", hex::encode(&tag_hash[..8])).into_bytes();

    let dir_end = super::crown::NPTB_HEADER_SIZE
        + usize::try_from(entry_count).expect("entry_count") * super::crown::NPTB_ENTRY_SIZE;
    let mut proof_table = vec![0u8; dir_end];
    proof_table[0..8].copy_from_slice(super::crown::NPTB_V1_MAGIC);
    proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());

    for idx in 0..entry_count {
        while !proof_table.len().is_multiple_of(8) {
            proof_table.push(0);
        }
        let nld1_off = proof_table.len() as u64;
        let mut nld1 = vec![0u8; super::crown::NLD1_HEADER_SIZE + 8];
        nld1[0..4].copy_from_slice(super::crown::NLD1_MAGIC);
        nld1[4..6].copy_from_slice(&super::crown::NLD1_VERSION_V1.to_le_bytes());
        nld1[6..8].copy_from_slice(&0u16.to_le_bytes());
        nld1[8..40].copy_from_slice(&[0xab; 32]);
        nld1[40..44].copy_from_slice(&1u32.to_le_bytes());
        nld1[44..48].copy_from_slice(&1u32.to_le_bytes());
        nld1[96..100].copy_from_slice(&idx.to_le_bytes());
        nld1[100..104].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        seal_nld1_internal_digest(&mut nld1);
        let nld1_b3 = blake3::hash(&nld1);
        proof_table.extend_from_slice(&nld1);

        let rec_off =
            super::crown::NPTB_HEADER_SIZE + usize::try_from(idx).expect("idx") * super::crown::NPTB_ENTRY_SIZE;
        let rec = &mut proof_table[rec_off..rec_off + super::crown::NPTB_ENTRY_SIZE];
        rec[128..160].copy_from_slice(nld1_b3.as_bytes());
        rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
        rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
        rec[184..188].copy_from_slice(&super::crown::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
        rec[188..192].copy_from_slice(&0u32.to_le_bytes());
    }

    let mut bytes = vec![0u8; super::crown::NPKG_V3_HEADER_SIZE];
    let symtab_off = bytes.len() as u64;
    bytes.extend_from_slice(&symtab);
    while !bytes.len().is_multiple_of(8) {
        bytes.push(0);
    }
    let metadata_off = bytes.len() as u64;
    bytes.extend_from_slice(&metadata);
    while !bytes.len().is_multiple_of(4096) {
        bytes.push(0);
    }
    let payload_off = bytes.len() as u64;
    bytes.extend_from_slice(&payload);
    while !bytes.len().is_multiple_of(4096) {
        bytes.push(0);
    }
    let exec_text_off = bytes.len() as u64;
    bytes.extend_from_slice(&exec_text);
    while !bytes.len().is_multiple_of(8) {
        bytes.push(0);
    }
    let proof_table_offset = bytes.len() as u64;
    let proof_table_len = proof_table.len() as u64;
    bytes.extend_from_slice(&proof_table);

    let flags = super::crown::NPKG_FLAG_HAS_EXEC_TEXT
        | super::crown::NPKG_FLAG_ELF_EXEC
        | super::crown::NPKG_FLAG_FAT_MULTI_ISA
        | super::crown::NPKG_FLAG_HAS_PROOF_TABLE;
    bytes[0..8].copy_from_slice(super::crown::NPKG_V3_MAGIC);
    bytes[8..12].copy_from_slice(&super::crown::NPKG_VERSION_V3.to_le_bytes());
    bytes[12..16].copy_from_slice(&flags.to_le_bytes());
    let payload_b3 = blake3::hash(&payload);
    bytes[112..144].copy_from_slice(payload_b3.as_bytes());
    bytes[144..152].copy_from_slice(&symtab_off.to_le_bytes());
    bytes[152..156].copy_from_slice(&sym_count.to_le_bytes());
    bytes[156..160].copy_from_slice(&super::crown::NPKG_SYMTAB_ENTRY_SIZE.to_le_bytes());
    bytes[160..168].copy_from_slice(&metadata_off.to_le_bytes());
    bytes[168..176].copy_from_slice(&(metadata.len() as u64).to_le_bytes());
    bytes[176..184].copy_from_slice(&payload_off.to_le_bytes());
    bytes[184..192].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes[192..200].copy_from_slice(&exec_text_off.to_le_bytes());
    bytes[200..208].copy_from_slice(&(exec_text.len() as u64).to_le_bytes());
    let total_file_len = bytes.len() as u64;
    bytes[240..248].copy_from_slice(&total_file_len.to_le_bytes());
    bytes[248..256].copy_from_slice(&0u64.to_le_bytes());
    bytes[256..288].copy_from_slice(blake3::hash(&symtab).as_bytes());
    bytes[288..320].copy_from_slice(blake3::hash(&metadata).as_bytes());
    bytes[320..352].copy_from_slice(payload_b3.as_bytes());
    bytes[352..384].copy_from_slice(blake3::hash(&exec_text).as_bytes());

    bytes[512..520].copy_from_slice(&proof_table_offset.to_le_bytes());
    bytes[520..528].copy_from_slice(&proof_table_len.to_le_bytes());
    bytes[528..532].copy_from_slice(&entry_count.to_le_bytes());
    bytes[532..536].copy_from_slice(&(super::crown::NPTB_ENTRY_SIZE as u32).to_le_bytes());
    bytes[536..540].copy_from_slice(&super::crown::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
    bytes[540..544].copy_from_slice(&0u32.to_le_bytes());

    reseal_npkg_v3_headers(&mut bytes);
    bytes
}

fn reseal_npkg_v3_headers(bytes: &mut [u8]) {
    let table_offset = usize::try_from(u64::from_le_bytes(bytes[512..520].try_into().expect("offset")))
        .expect("table_offset fits usize");
    let table_len =
        usize::try_from(u64::from_le_bytes(bytes[520..528].try_into().expect("len"))).expect("table_len fits usize");
    if table_offset + table_len <= bytes.len() {
        let table_hash = blake3::hash(&bytes[table_offset..table_offset + table_len]);
        bytes[544..576].copy_from_slice(table_hash.as_bytes());
    }
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::crown::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bytes[512..576]);
    bytes[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let hdr_hash = blake3::hash(&bytes[0..480]);
    bytes[480..512].copy_from_slice(hdr_hash.as_bytes());
}

struct MantleFixture {
    _workspace: crate::test_support::ProcessWorkspace,
    root_path: std::path::PathBuf,
    bin_file: std::path::PathBuf,
    ca_dir: std::path::PathBuf,
    pins_file: std::path::PathBuf,
    signing_key: ed25519_dalek::SigningKey,
    store_bin_path: String,
    store_ca_dir: String,
}

impl MantleFixture {
    fn new(label: &str, store_bin_path: &str, store_ca_dir: &str) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("isolated mantle workspace");
        let root_path = workspace.join("state-root");
        let ca_dir = workspace.join("fleet-tcb-ca");
        std::fs::create_dir_all(&root_path).expect("create state root");
        std::fs::create_dir_all(&ca_dir).expect("create ca dir");

        let bin_file = workspace.join("molten-test-bin");
        std::fs::write(&bin_file, b"\x7fELF\x02\x01\x01\x00mantle-zero-nix-test-binary").expect("write test binary");

        let valid_lms_pubkey_blake3 = blake3::hash(b"operator-production-lms-root-key-v1").to_hex().to_string();
        let mut bundles_json = Vec::with_capacity(FIXTURE_BUNDLES.len());
        for name in FIXTURE_BUNDLES {
            let npkg_bytes = build_valid_npkg_v3(name.as_bytes(), 2);
            let npkg_hash = blake3::hash(&npkg_bytes).to_hex().to_string();
            std::fs::write(ca_dir.join(name), &npkg_bytes).expect("write fixture npkg");
            bundles_json.push(serde_json::json!({
                "filename": name,
                "blake3": npkg_hash,
                "lms_pubkey_blake3": valid_lms_pubkey_blake3,
            }));
        }

        let pins_file = ca_dir.join(super::crown::FLEET_TCB_PINS_FILE);
        let pins = serde_json::json!({
            "schema": super::crown::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": valid_lms_pubkey_blake3,
            "bundles": bundles_json,
            "note": "fixture-a",
        });
        std::fs::write(&pins_file, serde_json::to_vec_pretty(&pins).expect("serialize pins")).expect("write pins");

        let signing_key = ed25519_dalek::SigningKey::from_bytes(&[0x42; 32]);
        Self {
            _workspace: workspace,
            root_path,
            bin_file,
            ca_dir,
            pins_file,
            signing_key,
            store_bin_path: store_bin_path.to_owned(),
            store_ca_dir: store_ca_dir.to_owned(),
        }
    }

    fn trusted_pubkeys(&self) -> Vec<String> {
        vec![hex::encode(self.signing_key.verifying_key().to_bytes())]
    }

    fn fs(&self) -> MappedMantleFs {
        MappedMantleFs {
            dirs: std::collections::BTreeMap::from([(
                std::path::PathBuf::from(&self.store_ca_dir),
                self.ca_dir.clone(),
            )]),
            bins: std::collections::BTreeMap::from([(
                std::path::PathBuf::from(&self.store_bin_path),
                self.bin_file.clone(),
            )]),
        }
    }

    fn seal_for_selected_with_key(&self, key: &ed25519_dalek::SigningKey) -> super::crown::MantleTrust {
        let bin_hash = blake3::hash(&std::fs::read(&self.bin_file).expect("read test bin"));
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::crown::seal_mantle_trust_from_digests(
            &super::crown::TrustDigestInputs {
                host: "britton-mac-pro",
                molten_bin_path: &self.store_bin_path,
                molten_bin_hash: bin_hash,
                fleet_tcb_ca_dir: &self.store_ca_dir,
                fleet_tcb_pins_hash: pins_hash,
            },
            key,
        )
        .expect("seal mantle trust")
    }

    fn seal_for_selected(&self) -> super::crown::MantleTrust {
        self.seal_for_selected_with_key(&self.signing_key)
    }

    fn seal_for_current_process(&self) -> super::crown::MantleTrust {
        let bin_hash = super::measure::executing_hash().expect("hash /proc/self/exe");
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::crown::seal_mantle_trust_from_digests(
            &super::crown::TrustDigestInputs {
                host: "aspen2",
                molten_bin_path: &self.store_bin_path,
                molten_bin_hash: bin_hash,
                fleet_tcb_ca_dir: &self.store_ca_dir,
                fleet_tcb_pins_hash: pins_hash,
            },
            &self.signing_key,
        )
        .expect("seal mantle trust for current process")
    }
}

fn flip_first_bit_hex(hex_str: &str) -> String {
    let mut bytes = hex::decode(hex_str).expect("valid hex");
    bytes[0] ^= 0x01;
    hex::encode(bytes)
}
