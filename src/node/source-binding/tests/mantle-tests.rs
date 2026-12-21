//! Positive and fail-closed negative tests for `molten-node-source-trust-v2-mantle`.

const NIX_BIN_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-0.1.0/bin/molten";
const NIX_CA_DIR: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-noble-fleet-tcb-0.1.0";
const MANTLE_BIN_PATH: &str = "/mantle/store/cccccccccccccccccccccccccccccccc-molten-0.1.0/bin/molten";
const MANTLE_CA_DIR: &str = "/mantle/store/dddddddddddddddddddddddddddddddd-noble-fleet-tcb-0.1.0";

const FIXTURE_BUNDLES: [&str; 2] = ["noble-core-x86_64-aarch64.npkg", "noble-crypto-x86_64-aarch64.npkg"];

struct MappedMantleFs {
    dirs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    bins: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
}

impl super::mantle::MantleFs for MappedMantleFs {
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
    h.update(super::mantle::NLD1_DIGEST_DOMAIN);
    h.update(&nld1[0..super::mantle::NLD1_HEADER_PREFIX_BYTES]);
    h.update(&nld1[super::mantle::NLD1_HEADER_SIZE..]);
    nld1[super::mantle::NLD1_HEADER_PREFIX_BYTES..super::mantle::NLD1_HEADER_SIZE]
        .copy_from_slice(h.finalize().as_bytes());
}

fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
    let ehdr_size: usize = 64;
    let phent_size: usize = 56;
    let p_offset: u64 = 4096;
    let p_vaddr: u64 = 0x40_1000;
    let mut elf = vec![0u8; p_offset as usize + pf_x_code.len()];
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

    elf[p_offset as usize..p_offset as usize + pf_x_code.len()].copy_from_slice(pf_x_code);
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
    let mut symtab = vec![0u8; (sym_count as usize) * (super::mantle::NPKG_SYMTAB_ENTRY_SIZE as usize)];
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
    let nfat_dir_end = super::mantle::NFAT_HEADER_SIZE + 2 * super::mantle::NFAT_RECORD_SIZE;
    let mut payload = vec![0u8; nfat_dir_end];
    payload[0..8].copy_from_slice(super::mantle::NFAT_V1_MAGIC);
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

    let dir_end = super::mantle::NPTB_HEADER_SIZE + (entry_count as usize) * super::mantle::NPTB_ENTRY_SIZE;
    let mut proof_table = vec![0u8; dir_end];
    proof_table[0..8].copy_from_slice(super::mantle::NPTB_V1_MAGIC);
    proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());

    for idx in 0..entry_count {
        while !proof_table.len().is_multiple_of(8) {
            proof_table.push(0);
        }
        let nld1_off = proof_table.len() as u64;
        let mut nld1 = vec![0u8; super::mantle::NLD1_HEADER_SIZE + 8];
        nld1[0..4].copy_from_slice(super::mantle::NLD1_MAGIC);
        nld1[4..6].copy_from_slice(&super::mantle::NLD1_VERSION_V1.to_le_bytes());
        nld1[6..8].copy_from_slice(&0u16.to_le_bytes());
        nld1[8..40].copy_from_slice(&[0xab; 32]);
        nld1[40..44].copy_from_slice(&1u32.to_le_bytes());
        nld1[44..48].copy_from_slice(&1u32.to_le_bytes());
        nld1[96..100].copy_from_slice(&idx.to_le_bytes());
        nld1[100..104].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        seal_nld1_internal_digest(&mut nld1);
        let nld1_b3 = blake3::hash(&nld1);
        proof_table.extend_from_slice(&nld1);

        let rec_off = super::mantle::NPTB_HEADER_SIZE + (idx as usize) * super::mantle::NPTB_ENTRY_SIZE;
        let rec = &mut proof_table[rec_off..rec_off + super::mantle::NPTB_ENTRY_SIZE];
        rec[128..160].copy_from_slice(nld1_b3.as_bytes());
        rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
        rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
        rec[184..188].copy_from_slice(&super::mantle::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
        rec[188..192].copy_from_slice(&0u32.to_le_bytes());
    }

    let mut bytes = vec![0u8; super::mantle::NPKG_V3_HEADER_SIZE];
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

    let flags = super::mantle::NPKG_FLAG_HAS_EXEC_TEXT
        | super::mantle::NPKG_FLAG_ELF_EXEC
        | super::mantle::NPKG_FLAG_FAT_MULTI_ISA
        | super::mantle::NPKG_FLAG_HAS_PROOF_TABLE;
    bytes[0..8].copy_from_slice(super::mantle::NPKG_V3_MAGIC);
    bytes[8..12].copy_from_slice(&super::mantle::NPKG_VERSION_V3.to_le_bytes());
    bytes[12..16].copy_from_slice(&flags.to_le_bytes());
    let payload_b3 = blake3::hash(&payload);
    bytes[112..144].copy_from_slice(payload_b3.as_bytes());
    bytes[144..152].copy_from_slice(&symtab_off.to_le_bytes());
    bytes[152..156].copy_from_slice(&sym_count.to_le_bytes());
    bytes[156..160].copy_from_slice(&super::mantle::NPKG_SYMTAB_ENTRY_SIZE.to_le_bytes());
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
    bytes[532..536].copy_from_slice(&(super::mantle::NPTB_ENTRY_SIZE as u32).to_le_bytes());
    bytes[536..540].copy_from_slice(&super::mantle::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
    bytes[540..544].copy_from_slice(&0u32.to_le_bytes());

    reseal_npkg_v3_headers(&mut bytes);
    bytes
}

fn reseal_npkg_v3_headers(bytes: &mut [u8]) {
    let table_offset = u64::from_le_bytes(bytes[512..520].try_into().expect("offset")) as usize;
    let table_len = u64::from_le_bytes(bytes[520..528].try_into().expect("len")) as usize;
    if table_offset + table_len <= bytes.len() {
        let table_hash = blake3::hash(&bytes[table_offset..table_offset + table_len]);
        bytes[544..576].copy_from_slice(table_hash.as_bytes());
    }
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::mantle::NPKG_V3_EXT_HDR_DOMAIN);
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

        let pins_file = ca_dir.join(super::mantle::FLEET_TCB_PINS_FILE);
        let pins = serde_json::json!({
            "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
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

    fn seal_for_selected_with_key(&self, key: &ed25519_dalek::SigningKey) -> super::mantle::MantleTrust {
        let bin_hash = blake3::hash(&std::fs::read(&self.bin_file).expect("read test bin"));
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::mantle::seal_mantle_trust_from_digests(
            "britton-mac-pro",
            &self.store_bin_path,
            bin_hash,
            &self.store_ca_dir,
            pins_hash,
            key,
        )
        .expect("seal mantle trust")
    }

    fn seal_for_selected(&self) -> super::mantle::MantleTrust {
        self.seal_for_selected_with_key(&self.signing_key)
    }

    fn seal_for_current_process(&self) -> super::mantle::MantleTrust {
        let bin_hash = super::measure::executing_hash().expect("hash /proc/self/exe");
        let pins_hash = blake3::hash(&std::fs::read(&self.pins_file).expect("read pins"));
        super::mantle::seal_mantle_trust_from_digests(
            "aspen2",
            &self.store_bin_path,
            bin_hash,
            &self.store_ca_dir,
            pins_hash,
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

#[test]
fn mantle_v2_admits_selected_output_and_current_process_with_zero_nix_and_records_honest_non_claims() {
    for (label, bin_path, ca_dir) in [
        ("mantle-v2-nix-store", NIX_BIN_PATH, NIX_CA_DIR),
        ("mantle-v2-mantle-store", MANTLE_BIN_PATH, MANTLE_CA_DIR),
    ] {
        let fixture = MantleFixture::new(label, bin_path, ca_dir);
        let trust = fixture.seal_for_selected();
        let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize trust");
        let trusted_keys = fixture.trusted_pubkeys();
        let accepted = super::mantle::admit_measured_with_fs(
            &trust_bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect("v2-mantle selected-output admission succeeds with pinned key and real 576-byte npkg v3 bundles");

        assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&trust_bytes));
        assert_eq!(accepted.gate_ref, crate::codec::canonical_hash(&accepted.gate_value).expect("gate hash"));
        assert_eq!(
            accepted.validation_ref,
            crate::codec::canonical_hash(&accepted.validation_value).expect("validation hash")
        );
        let validation_text = format!("{:?}", accepted.validation_value);
        assert!(validation_text.contains("node-source-binding-validation-v2"), "{validation_text}");
        assert!(validation_text.contains(super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
        assert!(validation_text.contains(super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");

        let gate_text = crate::codec::to_text(&accepted.gate_value).expect("render gate value");
        assert!(gate_text.contains("fleet-tcb-npkg-v3-bundle"), "{gate_text}");
        assert!(gate_text.contains(FIXTURE_BUNDLES[0]), "{gate_text}");
        assert!(gate_text.contains(FIXTURE_BUNDLES[1]), "{gate_text}");
        assert!(gate_text.contains("mantle-source-gate-non-claims-v1"), "{gate_text}");
        assert!(gate_text.contains("<nld1_cic_replayed #f>"), "{gate_text}");
        assert!(gate_text.contains("<lms_signature_verified #f>"), "{gate_text}");
    }

    // CurrentProcess measurement hashes `/proc/self/exe` directly.
    let fixture = MantleFixture::new("mantle-v2-current-proc", NIX_BIN_PATH, NIX_CA_DIR);
    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize current-process trust");
    let trusted_keys = fixture.trusted_pubkeys();
    let accepted = super::mantle::admit_measured_with_fs(
        &trust_bytes,
        super::Measurement::CurrentProcess,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("v2-mantle current-process admission succeeds with pinned key");
    let validation_text = format!("{:?}", accepted.validation_value);
    assert!(validation_text.contains(super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");
}

#[test]
fn mantle_v2_manifest_supports_field_aliases_and_optional_total_dual_isa_kernels_fallback() {
    let fixture = MantleFixture::new("mantle-v2-manifest-aliases", NIX_BIN_PATH, NIX_CA_DIR);
    let b1 = build_valid_npkg_v3(b"alias-bundle-1", 32);
    let b2 = build_valid_npkg_v3(b"alias-bundle-2", 32);
    std::fs::write(fixture.ca_dir.join("bundle-a.npkg"), &b1).expect("write bundle-a");
    std::fs::write(fixture.ca_dir.join("bundle-b.npkg"), &b2).expect("write bundle-b");

    // Case 1: Omit total_dual_isa_kernels, use field aliases (`file`/`npkg_blake3` and
    // `path`/`artifact_blake3`): 32/2 + 32/2 = 32 >= 32 -> ACCEPTED.
    let aliased_pins = serde_json::json!({
        "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
        "bundles": [
            { "file": "bundle-a.npkg", "npkg_blake3": blake3::hash(&b1).to_hex().as_str() },
            { "path": "bundle-b.npkg", "artifact_blake3": blake3::hash(&b2).to_hex().as_str() },
        ],
    });
    std::fs::write(&fixture.pins_file, serde_json::to_vec(&aliased_pins).expect("serialize")).expect("write pins");
    let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
    let trusted_keys = fixture.trusted_pubkeys();
    super::mantle::admit_measured_with_fs(
        &trust_bytes,
        super::Measurement::SelectedOutput,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("manifest aliases and derived total_dual_isa_kernels >= 32 must be accepted");

    // Case 2: `bundle` alias with omitted total_dual_isa_kernels and only 2 entries (2/2 = 1 < 32)
    // -> FAILS CLOSED.
    let small = build_valid_npkg_v3(b"too-few-kernels", 2);
    std::fs::write(fixture.ca_dir.join("small.npkg"), &small).expect("write small");
    let too_few_pins = serde_json::json!({
        "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
        "bundles": [
            { "bundle": "small.npkg", "blake3": blake3::hash(&small).to_hex().as_str() },
        ],
    });
    std::fs::write(&fixture.pins_file, serde_json::to_vec(&too_few_pins).expect("serialize")).expect("write pins");
    let small_trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &small_trust_bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("derived dual-ISA kernel count < 32 must fail closed")
    );
    assert!(err.contains("below minimum"), "{err}");
}

#[test]
fn mantle_v2_rejects_self_signed_untrusted_keypair_and_empty_allowlist() {
    let fixture = MantleFixture::new("mantle-v2-self-signed", NIX_BIN_PATH, NIX_CA_DIR);
    let pinned_keys = fixture.trusted_pubkeys();

    // Freshly generated attacker keypair signs its own trust JSON cleanly: MUST FAIL CLOSED.
    let attacker_seed = super::mantle::generate_ed25519_seed().expect("fresh attacker seed");
    let attacker_key = ed25519_dalek::SigningKey::from_bytes(&attacker_seed);
    assert_ne!(
        attacker_key.verifying_key().to_bytes(),
        fixture.signing_key.verifying_key().to_bytes(),
        "attacker key must differ from pinned operator key"
    );
    let self_signed_trust = fixture.seal_for_selected_with_key(&attacker_key);
    let self_signed_bytes = serde_json::to_vec_pretty(&self_signed_trust).expect("serialize self-signed trust");

    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &self_signed_bytes,
            super::Measurement::SelectedOutput,
            &pinned_keys,
            &fixture.fs(),
        )
        .expect_err("self-signed untrusted Ed25519 keypair must fail closed")
    );
    assert!(err.contains("pinned operator allowlist"), "{err}");

    // Empty pinned allowlist MUST FAIL CLOSED even for the legitimate operator keypair.
    let legitimate_trust = fixture.seal_for_selected();
    let legitimate_bytes = serde_json::to_vec_pretty(&legitimate_trust).expect("serialize legitimate trust");
    let empty_err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &legitimate_bytes,
            super::Measurement::SelectedOutput,
            &[],
            &fixture.fs(),
        )
        .expect_err("empty pinned allowlist must fail closed")
    );
    assert!(empty_err.contains("non-empty pinned ed25519 public-key allowlist"), "{empty_err}");

    // Live admission::load_measured also rejects a freshly generated self-signed keypair
    // (fails closed when trust roots are missing OR when the key is not pinned).
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &self_signed_bytes)
        .expect("write self-signed trust");
    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open state root");
    super::admission::load_measured(&root, super::Measurement::SelectedOutput)
        .expect_err("live admission::load_measured must reject self-signed unpinned keypair");

    // Pinned operator keypair IS ACCEPTED.
    super::mantle::admit_measured_with_fs(
        &legitimate_bytes,
        super::Measurement::SelectedOutput,
        &pinned_keys,
        &fixture.fs(),
    )
    .expect("pinned operator keypair must be accepted");
}

#[test]
fn mantle_v2_operator_trust_roots_env_file_symlink_and_traversal_fail_closed() {
    let workspace = crate::test_support::process_workspace("mantle-v2-trust-roots").expect("isolated workspace");
    let key_a = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[0x11; 32]).verifying_key().to_bytes());
    let key_b = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[0x22; 32]).verifying_key().to_bytes());

    // Valid env list parses multiple keys.
    let parsed_env = super::mantle::load_operator_trusted_ed25519_public_keys_from(
        Some(std::ffi::OsString::from(format!("{key_a}, {key_b}"))),
        &workspace.join("nonexistent.json"),
    )
    .expect("valid comma-separated env pubkeys parse");
    assert_eq!(parsed_env, vec![key_a.clone(), key_b.clone()]);

    // Empty env var fails closed even when a valid trust-roots file exists (no silent fallback).
    let roots_file = workspace.join("trusted-source-gate-pubkeys.json");
    let valid_file = serde_json::json!({
        "schema": super::mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [key_a],
    });
    std::fs::write(&roots_file, serde_json::to_vec_pretty(&valid_file).expect("serialize roots")).expect("write roots");
    super::mantle::load_operator_trusted_ed25519_public_keys_from(Some(std::ffi::OsString::from("   ")), &roots_file)
        .expect_err("empty env var must fail closed without falling back");

    // Absent env var loads pinned trust-roots regular file.
    let loaded_file = super::mantle::load_operator_trusted_ed25519_public_keys_from(None, &roots_file)
        .expect("valid trust-roots file loads");
    assert_eq!(loaded_file, vec![key_a.clone()]);

    // Symlinked trust-roots file MUST FAIL CLOSED (O_NOFOLLOW).
    let symlink_roots = workspace.join("symlink-trusted-pubkeys.json");
    std::os::unix::fs::symlink(&roots_file, &symlink_roots).expect("symlink roots file");
    super::mantle::load_trusted_ed25519_public_keys_from_file(&symlink_roots)
        .expect_err("symlinked trust-roots file must fail closed");

    // Symlinked parent directory MUST FAIL CLOSED.
    let real_sub = workspace.join("real-sub");
    std::fs::create_dir_all(&real_sub).expect("create real sub");
    let real_sub_file = real_sub.join("trusted-source-gate-pubkeys.json");
    std::fs::write(&real_sub_file, serde_json::to_vec(&valid_file).expect("serialize")).expect("write");
    let symlink_dir = workspace.join("link-sub");
    std::os::unix::fs::symlink(&real_sub, &symlink_dir).expect("symlink parent dir");
    super::mantle::load_trusted_ed25519_public_keys_from_file(&symlink_dir.join("trusted-source-gate-pubkeys.json"))
        .expect_err("trust-roots file under symlinked parent directory must fail closed");

    // Symlinked GRANDPARENT directory (`link-grandparent/real-child/trusted-source-gate-pubkeys.json`)
    // MUST FAIL CLOSED (atomic segment-by-segment O_NOFOLLOW walk from `/`).
    let real_grandparent = workspace.join("real-grandparent");
    let real_child = real_grandparent.join("real-child");
    std::fs::create_dir_all(&real_child).expect("create real grandparent/child");
    std::fs::write(
        real_child.join("trusted-source-gate-pubkeys.json"),
        serde_json::to_vec(&valid_file).expect("serialize"),
    )
    .expect("write grandparent child roots");
    let link_grandparent = workspace.join("link-grandparent");
    std::os::unix::fs::symlink(&real_grandparent, &link_grandparent).expect("symlink grandparent dir");
    super::mantle::load_trusted_ed25519_public_keys_from_file(
        &link_grandparent.join("real-child").join("trusted-source-gate-pubkeys.json"),
    )
    .expect_err("trust-roots file under symlinked grandparent directory must fail closed");

    // Relative, `..` traversal, `.` curdir, and NUL paths MUST FAIL CLOSED.
    let traversal_path = real_sub.join("../trusted-source-gate-pubkeys.json");
    let curdir_path = workspace.join("./trusted-source-gate-pubkeys.json");
    for bad_path in [
        std::path::PathBuf::from("trusted-source-gate-pubkeys.json"),
        traversal_path,
        curdir_path,
        std::path::PathBuf::from("/etc/molten/bad\0roots.json"),
    ] {
        super::mantle::load_trusted_ed25519_public_keys_from_file(&bad_path)
            .expect_err(&format!("bad trust-roots path '{}' must fail closed", bad_path.display()));
    }

    // Missing trust-roots file fails closed.
    super::mantle::load_operator_trusted_ed25519_public_keys_from(None, &workspace.join("missing-roots.json"))
        .expect_err("missing trust-roots file must fail closed");

    // Empty ed25519_public_keys in file fails closed.
    let empty_file = serde_json::json!({
        "schema": super::mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [],
    });
    super::mantle::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&empty_file).expect("serialize"))
        .expect_err("empty trust-roots JSON must fail closed");

    // Duplicate keys in env or file fail closed.
    super::mantle::parse_trusted_ed25519_public_keys_env(&format!("{key_a},{key_a}"))
        .expect_err("duplicate pinned key in env must fail closed");

    // Unknown field or wrong schema in trust-roots JSON fails closed.
    let bad_schema = serde_json::json!({
        "schema": "wrong-schema-v0",
        "ed25519_public_keys": [key_a],
    });
    super::mantle::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&bad_schema).expect("serialize"))
        .expect_err("wrong trust-roots schema must fail closed");
    let unknown_field = serde_json::json!({
        "schema": super::mantle::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [key_a],
        "extra": true,
    });
    super::mantle::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&unknown_field).expect("serialize"))
        .expect_err("unknown field in trust-roots JSON must fail closed");
}

#[test]
fn mantle_v2_passes_node_init_run_and_live_serve_startup_with_zero_nix() {
    let fixture = MantleFixture::new("mantle-v2-node-serve", NIX_BIN_PATH, NIX_CA_DIR);
    super::super::init_local(&super::super::InitInput {
        state_root: &fixture.root_path,
        node_id: "node:mantle-zero-nix",
    })
    .expect("node init succeeds");

    let trust = fixture.seal_for_current_process();
    let trust_bytes = serde_json::to_vec_pretty(&trust).expect("serialize trust");
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &trust_bytes).expect("write trust file");

    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open state root");
    let trusted_keys = fixture.trusted_pubkeys();
    let accepted = super::mantle::admit_measured_with_fs(
        &trust_bytes,
        super::Measurement::CurrentProcess,
        &trusted_keys,
        &fixture.fs(),
    )
    .expect("v2-mantle admission succeeds");
    let run = super::super::running::run_local_with_accepted_for_tests(&root, accepted)
        .expect("node startup with v2-mantle accepted source succeeds");
    assert!(run.startup_ref.starts_with("blake3:"));

    let validation_text = std::fs::read_to_string(fixture.root_path.join("source-binding-validation.preserves"))
        .expect("source-binding-validation.preserves written");
    assert!(validation_text.contains(super::mantle::MANTLE_TRUST_SCHEMA), "{validation_text}");
    assert!(validation_text.contains(super::mantle::MANTLE_PRODUCER_PROFILE), "{validation_text}");

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    runtime.block_on(async {
        let bound = super::super::bind_control_live_listener(&super::super::ControlLiveServeInput {
            state_root: &fixture.root_path,
            topic: super::super::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_events: 1,
            event_timeout_ms: 50,
            max_requests_per_tick: 1,
            supervisor_policy_value: None,
            bind_addr: None,
        })
        .await
        .expect("live Iroh listener binds cleanly after v2-mantle startup");
        assert!(bound.bound_endpoint_id().starts_with("iroh:"));
        let ticket_text = crate::codec::to_text(bound.live_ticket_value()).expect("encode live ticket");
        assert!(!ticket_text.is_empty());
        let stopped = bound.serve_until(async {}).await.expect("clean immediate shutdown");
        assert!(stopped.is_none());
    });
}

#[test]
fn mantle_v2_rejects_deleted_and_one_byte_tampered_npkg_files() {
    // Case 1: Deleting a pinned .npkg file causes admission to FAIL CLOSED.
    let deleted = MantleFixture::new("mantle-v2-deleted-npkg", NIX_BIN_PATH, NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&deleted.seal_for_selected()).expect("serialize trust");
    let trusted_keys = deleted.trusted_pubkeys();
    std::fs::remove_file(deleted.ca_dir.join(FIXTURE_BUNDLES[0])).expect("delete pinned npkg");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &trust_bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &deleted.fs(),
        )
        .expect_err("deleting a pinned .npkg file must fail closed")
    );
    assert!(err.contains(FIXTURE_BUNDLES[0]), "{err}");

    // Case 2: Flipping 1 byte in a pinned .npkg file causes admission to FAIL CLOSED.
    let tampered = MantleFixture::new("mantle-v2-tampered-npkg", NIX_BIN_PATH, NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&tampered.seal_for_selected()).expect("serialize trust");
    let trusted_keys = tampered.trusted_pubkeys();
    let target_npkg = tampered.ca_dir.join(FIXTURE_BUNDLES[1]);
    let mut npkg_bytes = std::fs::read(&target_npkg).expect("read npkg");
    let last = npkg_bytes.len() - 1;
    npkg_bytes[last] ^= 0x01;
    std::fs::write(&target_npkg, &npkg_bytes).expect("write tampered npkg");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &trust_bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &tampered.fs(),
        )
        .expect_err("flipping 1 byte in a pinned .npkg file must fail closed")
    );
    assert!(err.contains("BLAKE3 digest mismatch"), "{err}");

    // Case 3: seal_mantle_trust_paths also fails closed when a pinned .npkg is tampered.
    super::mantle::seal_mantle_trust_paths(
        "britton-mac-pro",
        &tampered.bin_file,
        &tampered.ca_dir,
        &tampered.signing_key,
    )
    .expect_err("sealing with tampered .npkg on disk must fail closed");
}

#[test]
fn mantle_v2_rejects_npkg_path_traversal_symlinks_dev_ci_lms_and_bad_pins_bundles() {
    // Path traversal, slashes, hidden names, and non-.npkg names in bundles[].filename fail closed.
    for bad_name in [
        "../evil.npkg",
        "subdir/evil.npkg",
        "/etc/evil.npkg",
        "evil\\win.npkg",
        ".hidden.npkg",
        ".npkg",
        "kernel.bin",
        "bad..name.npkg",
        "has\0nul.npkg",
    ] {
        let fixture = MantleFixture::new("mantle-v2-bad-bundle-name", NIX_BIN_PATH, NIX_CA_DIR);
        let dummy_hash = blake3::hash(b"dummy").to_hex().to_string();
        let bad_pins = serde_json::json!({
            "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [
                { "filename": bad_name, "blake3": dummy_hash }
            ],
        });
        std::fs::write(&fixture.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write pins");
        let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
        let trusted_keys = fixture.trusted_pubkeys();
        super::mantle::admit_measured_with_fs(
            &trust_bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err(&format!("bad bundle filename '{bad_name}' must fail closed"));
    }

    // Symlinked .npkg file inside CA dir fails closed (O_NOFOLLOW).
    let symlink_fixture = MantleFixture::new("mantle-v2-symlink-npkg", NIX_BIN_PATH, NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize trust");
    let trusted_keys = symlink_fixture.trusted_pubkeys();
    let pinned_path = symlink_fixture.ca_dir.join(FIXTURE_BUNDLES[0]);
    let relocated = symlink_fixture.ca_dir.join("real-target.npkg");
    std::fs::rename(&pinned_path, &relocated).expect("move npkg");
    std::os::unix::fs::symlink(&relocated, &pinned_path).expect("symlink npkg");
    super::mantle::admit_measured_with_fs(
        &trust_bytes,
        super::Measurement::SelectedOutput,
        &trusted_keys,
        &symlink_fixture.fs(),
    )
    .expect_err("symlinked .npkg file must fail closed");

    // Empty bundles array fails closed.
    let empty_bundles = serde_json::json!({
        "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [],
    });
    super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&empty_bundles).expect("serialize"))
        .expect_err("empty bundles array must fail closed");

    // Duplicate bundle filename fails closed.
    let valid_hash = blake3::hash(b"dup").to_hex().to_string();
    let dup_bundles = serde_json::json!({
        "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 36,
        "bundles": [
            { "filename": "dup.npkg", "blake3": valid_hash },
            { "filename": "dup.npkg", "blake3": valid_hash },
        ],
    });
    let dup_err = format!(
        "{:?}",
        super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&dup_bundles).expect("serialize"))
            .expect_err("duplicate bundle filename must fail closed")
    );
    assert!(dup_err.contains("duplicate"), "{dup_err}");

    // Known real CI dev LMS pubkey BLAKE3 and other dev/placeholder digests fail closed (both
    // top-level and per-bundle).
    let zero_hex = "0".repeat(64);
    let dev_hash = blake3::hash(b"dev").to_hex().to_string();
    let empty_hash = blake3::hash(b"").to_hex().to_string();
    for bad_lms in [
        super::mantle::DEV_CI_LMS_PUBKEY_BLAKE3_HEX,
        "dev",
        "dev-lms-key",
        zero_hex.as_str(),
        dev_hash.as_str(),
        empty_hash.as_str(),
    ] {
        let top_level = serde_json::json!({
            "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": bad_lms,
            "bundles": [
                { "filename": "ok.npkg", "blake3": valid_hash }
            ],
        });
        super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&top_level).expect("serialize"))
            .expect_err(&format!("top-level dev/CI lms_pubkey_blake3 '{bad_lms}' must fail closed"));

        let per_bundle = serde_json::json!({
            "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [
                { "filename": "ok.npkg", "blake3": valid_hash, "lms_pubkey_blake3": bad_lms }
            ],
        });
        super::mantle::validate_fleet_tcb_pins_bytes(&serde_json::to_vec(&per_bundle).expect("serialize"))
            .expect_err(&format!("per-bundle dev/CI lms_pubkey_blake3 '{bad_lms}' must fail closed"));
    }
}

#[test]
fn mantle_v2_rejects_spoofed_18_byte_and_malformed_576_byte_npkg_v3_containers() {
    let valid_base = build_valid_npkg_v3(b"base-valid-npkg", 2);
    let table_offset = u64::from_le_bytes(valid_base[512..520].try_into().expect("offset")) as usize;
    let first_nld1_rel =
        u64::from_le_bytes(valid_base[table_offset + 16 + 160..table_offset + 16 + 168].try_into().expect("nld1 off"))
            as usize;
    let first_nld1_abs = table_offset + first_nld1_rel;
    let first_nld1_len =
        u64::from_le_bytes(valid_base[table_offset + 16 + 168..table_offset + 16 + 176].try_into().expect("nld1 len"))
            as usize;

    let mut cases: Vec<(&str, Vec<u8>, &str)> = Vec::new();

    // 1. Substring-spoofed 18-byte fake container MUST be rejected.
    cases.push((
        "spoofed-18-byte-fake",
        b"NPKG\x03\x00\x00\x00NPTB\x01\x00\x00\x00NLD1\x01\x02\x03\x04".to_vec(),
        "below required 576-byte header",
    ));

    // 2. Padded 600-byte raw substring-spoofed container without valid hashes MUST be rejected.
    let mut padded_fake = vec![0u8; 600];
    padded_fake[0..8].copy_from_slice(super::mantle::NPKG_V3_MAGIC);
    padded_fake[8..12].copy_from_slice(&super::mantle::NPKG_VERSION_V3.to_le_bytes());
    padded_fake[12..16].copy_from_slice(&super::mantle::NPKG_FLAG_HAS_PROOF_TABLE.to_le_bytes());
    padded_fake[240..248].copy_from_slice(&600u64.to_le_bytes());
    padded_fake[576..584].copy_from_slice(super::mantle::NPTB_V1_MAGIC);
    padded_fake[584..588].copy_from_slice(super::mantle::NLD1_MAGIC);
    padded_fake[588..592].copy_from_slice(&[1, 2, 3, 4]);
    cases.push(("padded-substring-fake", padded_fake, "ext_hdr_blake3 digest mismatch"));

    // 3. Wrong magic.
    let mut bad_magic = valid_base.clone();
    bad_magic[0..8].copy_from_slice(b"NPKG\x02\x00\x00\x00");
    reseal_npkg_v3_headers(&mut bad_magic);
    cases.push(("wrong-magic", bad_magic, "header magic"));

    // 4. Wrong version (2 instead of 3).
    let mut bad_version = valid_base.clone();
    bad_version[8..12].copy_from_slice(&2u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_version);
    cases.push(("wrong-version", bad_version, "unsupported npkg bundle version"));

    // 5. Missing NPKG_FLAG_HAS_PROOF_TABLE (1 << 6) in base header flags.
    let mut missing_flag = valid_base.clone();
    missing_flag[12..16].copy_from_slice(&0u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut missing_flag);
    cases.push(("missing-proof-table-flag", missing_flag, "NPKG_FLAG_HAS_PROOF_TABLE"));

    // 6. Non-zero base header reserved [248..256].
    let mut bad_base_reserved = valid_base.clone();
    bad_base_reserved[248..256].copy_from_slice(&1u64.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_base_reserved);
    cases.push(("bad-base-reserved", bad_base_reserved, "reserved field [248..256]"));

    // 7. Unprefixed ext_hdr_blake3 (missing `noble-npkg-v3-ext-hdr/v1\0` domain separation).
    let mut unprefixed_ext_hash = valid_base.clone();
    let raw_ext_hash = blake3::hash(&unprefixed_ext_hash[512..576]);
    unprefixed_ext_hash[448..480].copy_from_slice(raw_ext_hash.as_bytes());
    let hdr_hash = blake3::hash(&unprefixed_ext_hash[0..480]);
    unprefixed_ext_hash[480..512].copy_from_slice(hdr_hash.as_bytes());
    cases.push(("unprefixed-ext-hdr-blake3", unprefixed_ext_hash, "ext_hdr_blake3 digest mismatch"));

    // 8. Mismatched total_file_len.
    let mut bad_len = valid_base.clone();
    bad_len[240..248].copy_from_slice(&((valid_base.len() as u64) + 8).to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_len);
    cases.push(("bad-total-file-len", bad_len, "total_file_len mismatch"));

    // 9. Tampered header_blake3.
    let mut bad_hdr_hash = valid_base.clone();
    bad_hdr_hash[480] ^= 0x01;
    cases.push(("bad-header-blake3", bad_hdr_hash, "header_blake3 digest mismatch"));

    // 10. Zero proof_entry_count.
    let mut zero_entries = valid_base.clone();
    zero_entries[528..532].copy_from_slice(&0u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut zero_entries);
    cases.push(("zero-proof-entries", zero_entries, "proof_entry_count"));

    // 11. Wrong extended header verification_depth.
    let mut bad_depth = valid_base.clone();
    bad_depth[536..540].copy_from_slice(&2u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_depth);
    cases.push(("bad-verification-depth", bad_depth, "verification_depth"));

    // 12. Non-zero ext_reserved.
    let mut bad_ext_reserved = valid_base.clone();
    bad_ext_reserved[540..544].copy_from_slice(&1u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_ext_reserved);
    cases.push(("bad-ext-reserved", bad_ext_reserved, "ext_reserved"));

    // 13. Tampered proof_table_blake3 (with domain-separated ext_hdr_blake3 resealed).
    let mut bad_table_hash = valid_base.clone();
    bad_table_hash[544] ^= 0x01;
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::mantle::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bad_table_hash[512..576]);
    bad_table_hash[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let hdr_hash = blake3::hash(&bad_table_hash[0..480]);
    bad_table_hash[480..512].copy_from_slice(hdr_hash.as_bytes());
    cases.push(("bad-proof-table-blake3", bad_table_hash, "proof_table_blake3 digest mismatch"));

    // 14. Wrong NPTB magic.
    let mut bad_nptb_magic = valid_base.clone();
    bad_nptb_magic[table_offset..table_offset + 8].copy_from_slice(b"NPTB\x02\x00\x00\x00");
    reseal_npkg_v3_headers(&mut bad_nptb_magic);
    cases.push(("bad-nptb-magic", bad_nptb_magic, "NPTB proof table missing"));

    // 15. Wrong entry verification_depth (`entry[184..188] != 3`).
    let mut bad_entry_depth = valid_base.clone();
    bad_entry_depth[table_offset + 16 + 184..table_offset + 16 + 188].copy_from_slice(&2u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_entry_depth);
    cases.push(("bad-entry-depth", bad_entry_depth, "entry verification_depth"));

    // 16. Non-zero entry_reserved (`entry[188..192] != 0`).
    let mut bad_entry_reserved = valid_base.clone();
    bad_entry_reserved[table_offset + 16 + 188..table_offset + 16 + 192].copy_from_slice(&1u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_entry_reserved);
    cases.push(("bad-entry-reserved", bad_entry_reserved, "entry_reserved"));

    // 17. Overlapping NLD1 entries inside proof_table_slice (entry 1 points to entry 0's blob).
    let mut overlapping_nld1 = valid_base.clone();
    let entry0 = overlapping_nld1[table_offset + 16..table_offset + 16 + 256].to_vec();
    overlapping_nld1[table_offset + 16 + 256..table_offset + 16 + 512].copy_from_slice(&entry0);
    reseal_npkg_v3_headers(&mut overlapping_nld1);
    cases.push(("overlapping-nld1", overlapping_nld1, "overlapping NLD1"));

    // 18. Non-zero NLD1 flags.
    let mut bad_nld1_flags = valid_base.clone();
    bad_nld1_flags[first_nld1_abs + 6..first_nld1_abs + 8].copy_from_slice(&1u16.to_le_bytes());
    seal_nld1_internal_digest(&mut bad_nld1_flags[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    let new_proof_hash = blake3::hash(&bad_nld1_flags[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    bad_nld1_flags[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(new_proof_hash.as_bytes());
    reseal_npkg_v3_headers(&mut bad_nld1_flags);
    cases.push(("bad-nld1-flags", bad_nld1_flags, "NLD1 flags must be 0"));

    // 19. Zero delta_decl_count in NLD1.
    let mut zero_delta_decls = valid_base.clone();
    zero_delta_decls[first_nld1_abs + 44..first_nld1_abs + 48].copy_from_slice(&0u32.to_le_bytes());
    seal_nld1_internal_digest(&mut zero_delta_decls[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    let zero_decl_hash = blake3::hash(&zero_delta_decls[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    zero_delta_decls[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(zero_decl_hash.as_bytes());
    reseal_npkg_v3_headers(&mut zero_delta_decls);
    cases.push(("zero-delta-decls", zero_delta_decls, "zero delta declarations"));

    // 20. All-zero NLD1 payload after 96-byte header.
    let mut all_zero_nld1 = valid_base.clone();
    all_zero_nld1[first_nld1_abs + super::mantle::NLD1_HEADER_SIZE..first_nld1_abs + first_nld1_len].fill(0);
    seal_nld1_internal_digest(&mut all_zero_nld1[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    let zero_proof_hash = blake3::hash(&all_zero_nld1[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    all_zero_nld1[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(zero_proof_hash.as_bytes());
    reseal_npkg_v3_headers(&mut all_zero_nld1);
    cases.push(("all-zero-nld1-payload", all_zero_nld1, "all-zero"));

    // 21. Tampered NLD1 internal payload digest (`nld1[64..96]`) with entry `nld1_b3` resealed.
    let mut bad_nld1_internal = valid_base.clone();
    bad_nld1_internal[first_nld1_abs + 64] ^= 0x01;
    let resealed_entry_b3 = blake3::hash(&bad_nld1_internal[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    bad_nld1_internal[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(resealed_entry_b3.as_bytes());
    reseal_npkg_v3_headers(&mut bad_nld1_internal);
    cases.push(("bad-nld1-internal-digest", bad_nld1_internal, "NLD1 internal payload BLAKE3 header digest mismatch"));

    // 22. Tampered entry `nld1_b3` (`entry[128..160]`) mismatch.
    let mut bad_nld1_hash = valid_base.clone();
    bad_nld1_hash[table_offset + 16 + 128] ^= 0x01;
    reseal_npkg_v3_headers(&mut bad_nld1_hash);
    cases.push(("bad-nld1-proof-blake3", bad_nld1_hash, "proof_blake3 digest mismatch"));

    for (label, bad_npkg, expected_err) in cases {
        let fixture = MantleFixture::new(&format!("mantle-v2-npkg-{label}"), NIX_BIN_PATH, NIX_CA_DIR);
        std::fs::write(fixture.ca_dir.join("bad.npkg"), &bad_npkg).expect("write bad npkg");
        let pins = serde_json::json!({
            "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [
                {
                    "filename": "bad.npkg",
                    "blake3": blake3::hash(&bad_npkg).to_hex().as_str(),
                }
            ],
        });
        std::fs::write(&fixture.pins_file, serde_json::to_vec(&pins).expect("serialize pins")).expect("write pins");
        let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
        let trusted_keys = fixture.trusted_pubkeys();
        let err = format!(
            "{:?}",
            super::mantle::admit_measured_with_fs(
                &trust_bytes,
                super::Measurement::SelectedOutput,
                &trusted_keys,
                &fixture.fs(),
            )
            .expect_err(&format!("malformed npkg case '{label}' must fail closed even when pinned+signed"))
        );
        assert!(err.contains(expected_err), "case {label}: expected '{expected_err}', got '{err}'");
    }
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_signature_hex() {
    let fixture = MantleFixture::new("mantle-v2-bad-sig", NIX_BIN_PATH, NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    trust.signature_hex = flip_first_bit_hex(&trust.signature_hex);
    let bytes = serde_json::to_vec(&trust).expect("serialize tampered trust");
    let trusted_keys = fixture.trusted_pubkeys();
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("1-bit signature tamper must fail closed")
    );
    assert!(err.contains("signature"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_fleet_tcb_pins_on_disk() {
    let fixture = MantleFixture::new("mantle-v2-tampered-pins", NIX_BIN_PATH, NIX_CA_DIR);
    let trust = fixture.seal_for_selected();
    let bytes = serde_json::to_vec(&trust).expect("serialize trust");
    let trusted_keys = fixture.trusted_pubkeys();

    // Flip 1 bit in `"fixture-a"` -> `"fixture-`"` (0x61 ^ 0x01) keeping valid JSON, schema, and kernel
    // count.
    let mut pins_on_disk = std::fs::read(&fixture.pins_file).expect("read pins");
    let pos = pins_on_disk
        .windows(b"fixture-a".len())
        .position(|window| window == b"fixture-a")
        .expect("find fixture-a")
        + b"fixture-".len();
    pins_on_disk[pos] ^= 0x01;
    std::fs::write(&fixture.pins_file, &pins_on_disk).expect("write tampered pins");

    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("1-bit tamper in fleet-tcb-pins.json on disk must fail closed")
    );
    assert!(err.contains("fleet-tcb-pins.json BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_one_bit_tamper_in_molten_bin_blake3_and_binary_mismatch() {
    let fixture = MantleFixture::new("mantle-v2-tampered-bin", NIX_BIN_PATH, NIX_CA_DIR);
    let trusted_keys = fixture.trusted_pubkeys();

    // Case 1: 1-bit tamper in molten_bin_blake3 in JSON without re-signing.
    let mut tampered_json = fixture.seal_for_selected();
    tampered_json.molten_bin_blake3 = flip_first_bit_hex(&tampered_json.molten_bin_blake3);
    let bytes = serde_json::to_vec(&tampered_json).expect("serialize");
    super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &trusted_keys, &fixture.fs())
        .expect_err("tampered molten_bin_blake3 in JSON must fail closed");

    // Case 2: validly signed trust, then 1-bit tamper in binary bytes on disk.
    let valid_trust = fixture.seal_for_selected();
    let valid_bytes = serde_json::to_vec(&valid_trust).expect("serialize");
    let mut bin_bytes = std::fs::read(&fixture.bin_file).expect("read binary");
    bin_bytes[0] ^= 0x01;
    std::fs::write(&fixture.bin_file, &bin_bytes).expect("write tampered binary");
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &valid_bytes,
            super::Measurement::SelectedOutput,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("1-bit tamper in selected binary on disk must fail closed")
    );
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");

    // Case 3: CurrentProcess mismatch against fixture binary hash.
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &valid_bytes,
            super::Measurement::CurrentProcess,
            &trusted_keys,
            &fixture.fs(),
        )
        .expect_err("executing process mismatch must fail closed")
    );
    assert!(err.contains("binary BLAKE3 digest mismatch"), "{err}");
}

#[test]
fn mantle_v2_rejects_unknown_field_in_trust_json() {
    let fixture = MantleFixture::new("mantle-v2-unknown-field", NIX_BIN_PATH, NIX_CA_DIR);
    let trust = fixture.seal_for_selected();
    let mut value = serde_json::to_value(&trust).expect("to_value");
    value
        .as_object_mut()
        .expect("object")
        .insert("unexpected_field".to_owned(), serde_json::json!(true));
    let bytes = serde_json::to_vec(&value).expect("serialize");
    std::fs::write(fixture.root_path.join("source-gate-trust.json"), &bytes).expect("write trust");

    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open root");
    let err = format!(
        "{:?}",
        super::admission::load_measured(&root, super::Measurement::SelectedOutput)
            .expect_err("unknown field must fail closed")
    );
    assert!(err.contains("unknown field"), "{err}");
}

#[test]
fn mantle_v2_rejects_wrong_ed25519_public_key_both_unpinned_and_pinned() {
    let fixture = MantleFixture::new("mantle-v2-wrong-pubkey", NIX_BIN_PATH, NIX_CA_DIR);
    let mut trust = fixture.seal_for_selected();
    let other_key = ed25519_dalek::SigningKey::from_bytes(&[0x99; 32]);
    let other_pubkey = hex::encode(other_key.verifying_key().to_bytes());
    trust.ed25519_public_key = other_pubkey.clone();
    let bytes = serde_json::to_vec(&trust).expect("serialize");

    // Case 1: other_pubkey is NOT in pinned allowlist -> rejected by allowlist.
    let err_unpinned = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &bytes,
            super::Measurement::SelectedOutput,
            &fixture.trusted_pubkeys(),
            &fixture.fs(),
        )
        .expect_err("unpinned wrong ed25519_public_key must fail closed")
    );
    assert!(err_unpinned.contains("pinned operator allowlist"), "{err_unpinned}");

    // Case 2: other_pubkey IS pinned alongside the signer, but signature was made by signing_key ->
    // rejected by Ed25519 verification.
    let mut both_pinned = fixture.trusted_pubkeys();
    both_pinned.push(other_pubkey);
    let err_sig = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &both_pinned, &fixture.fs(),)
            .expect_err("pinned wrong ed25519_public_key must fail signature verification")
    );
    assert!(err_sig.contains("signature"), "{err_sig}");
}

#[test]
fn mantle_v2_rejects_path_traversal_and_non_store_paths() {
    let fixture = MantleFixture::new("mantle-v2-traversal", NIX_BIN_PATH, NIX_CA_DIR);
    let base = fixture.seal_for_selected();
    let trusted_keys = fixture.trusted_pubkeys();

    for bad_ca in [
        "/nix/store/bbbb-noble-fleet-tcb/../evil",
        "/mantle/store/../etc",
        "/tmp/noble-fleet-tcb",
        "relative/fleet-tcb",
        "/nix/store/bbbb-noble-fleet-tcb/",
        "/nix/store/./bbbb-noble-fleet-tcb",
    ] {
        let mut trust = base.clone();
        trust.fleet_tcb_ca_dir = bad_ca.to_owned();
        let bytes = serde_json::to_vec(&trust).expect("serialize");
        std::fs::write(fixture.root_path.join("source-gate-trust.json"), &bytes).expect("write trust");
        let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open root");
        super::admission::load_measured(&root, super::Measurement::SelectedOutput)
            .expect_err(&format!("bad fleet_tcb_ca_dir {bad_ca} must fail closed"));
    }

    for bad_bin in ["/nix/store/aaaa-molten/../bin/molten", "/usr/bin/molten", "/tmp/molten"] {
        let mut trust = base.clone();
        trust.molten_bin_path = bad_bin.to_owned();
        let bytes = serde_json::to_vec(&trust).expect("serialize");
        super::mantle::admit_measured_with_fs(&bytes, super::Measurement::SelectedOutput, &trusted_keys, &fixture.fs())
            .expect_err(&format!("bad molten_bin_path {bad_bin} must fail closed"));
    }
}

#[test]
fn mantle_v2_rejects_invalid_pins_manifest_symlink_and_oversized_pins() {
    // Low kernel count (< 32) rejected even when signed cleanly.
    let low_kernels = MantleFixture::new("mantle-v2-low-kernels", NIX_BIN_PATH, NIX_CA_DIR);
    let sample_hash = blake3::hash(&build_valid_npkg_v3(b"low", 2)).to_hex().to_string();
    let bad_pins = serde_json::json!({
        "schema": super::mantle::FLEET_TCB_PINS_SCHEMA,
        "total_dual_isa_kernels": 31,
        "bundles": [{ "filename": FIXTURE_BUNDLES[0], "blake3": sample_hash }],
    });
    std::fs::write(&low_kernels.pins_file, serde_json::to_vec(&bad_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&low_kernels.seal_for_selected()).expect("serialize");
    let low_keys = low_kernels.trusted_pubkeys();
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &trust_bytes,
            super::Measurement::SelectedOutput,
            &low_keys,
            &low_kernels.fs(),
        )
        .expect_err("total_dual_isa_kernels < 32 must fail closed")
    );
    assert!(err.contains("below minimum"), "{err}");

    // Wrong schema rejected even when signed cleanly.
    let bad_schema = MantleFixture::new("mantle-v2-bad-pins-schema", NIX_BIN_PATH, NIX_CA_DIR);
    let wrong_pins = serde_json::json!({
        "schema": "noble-fleet-tcb-wrong/v0",
        "total_dual_isa_kernels": 64,
        "bundles": [{ "filename": FIXTURE_BUNDLES[0], "blake3": sample_hash }],
    });
    std::fs::write(&bad_schema.pins_file, serde_json::to_vec(&wrong_pins).expect("serialize")).expect("write");
    let trust_bytes = serde_json::to_vec(&bad_schema.seal_for_selected()).expect("serialize");
    let bad_schema_keys = bad_schema.trusted_pubkeys();
    let err = format!(
        "{:?}",
        super::mantle::admit_measured_with_fs(
            &trust_bytes,
            super::Measurement::SelectedOutput,
            &bad_schema_keys,
            &bad_schema.fs(),
        )
        .expect_err("wrong fleet-tcb-pins.json schema must fail closed")
    );
    assert!(err.contains("unsupported fleet-tcb-pins.json schema"), "{err}");

    // Symlink fleet-tcb-pins.json rejected (O_NOFOLLOW).
    let symlink_fixture = MantleFixture::new("mantle-v2-symlink-pins", NIX_BIN_PATH, NIX_CA_DIR);
    let trust_bytes = serde_json::to_vec(&symlink_fixture.seal_for_selected()).expect("serialize");
    let symlink_keys = symlink_fixture.trusted_pubkeys();
    let target = symlink_fixture.ca_dir.join("real-pins.json");
    std::fs::rename(&symlink_fixture.pins_file, &target).expect("move pins");
    std::os::unix::fs::symlink(&target, &symlink_fixture.pins_file).expect("symlink pins");
    super::mantle::admit_measured_with_fs(
        &trust_bytes,
        super::Measurement::SelectedOutput,
        &symlink_keys,
        &symlink_fixture.fs(),
    )
    .expect_err("symlinked fleet-tcb-pins.json must fail closed");

    // Oversized fleet-tcb-pins.json (> 1 MiB) rejected.
    let oversized_fixture = MantleFixture::new("mantle-v2-oversized-pins", NIX_BIN_PATH, NIX_CA_DIR);
    let oversized_pad = "x".repeat(1_048_576);
    let oversized_json = format!(
        r#"{{"schema":"{}","total_dual_isa_kernels":36,"bundles":[],"pad":"{oversized_pad}"}}"#,
        super::mantle::FLEET_TCB_PINS_SCHEMA
    );
    std::fs::write(&oversized_fixture.pins_file, oversized_json.as_bytes()).expect("write oversized pins");
    let oversized_trust = serde_json::to_vec(&oversized_fixture.seal_for_selected()).expect("serialize");
    let oversized_keys = oversized_fixture.trusted_pubkeys();
    super::mantle::admit_measured_with_fs(
        &oversized_trust,
        super::Measurement::SelectedOutput,
        &oversized_keys,
        &oversized_fixture.fs(),
    )
    .expect_err("oversized fleet-tcb-pins.json (> 1 MiB) must fail closed");

    let upper_fixture = MantleFixture::new("mantle-v2-upper-hex", NIX_BIN_PATH, NIX_CA_DIR);
    let upper_keys = upper_fixture.trusted_pubkeys();

    // Empty host and NUL-byte host rejected.
    for bad_host in ["", "britton\0mac"] {
        let mut bad_host_trust = upper_fixture.seal_for_selected();
        bad_host_trust.host = bad_host.to_owned();
        let bad_host_bytes = serde_json::to_vec(&bad_host_trust).expect("serialize");
        super::mantle::admit_measured_with_fs(
            &bad_host_bytes,
            super::Measurement::SelectedOutput,
            &upper_keys,
            &upper_fixture.fs(),
        )
        .expect_err("empty or NUL host must fail closed");
    }

    // Uppercase hex rejected.
    let mut upper_trust = upper_fixture.seal_for_selected();
    upper_trust.molten_bin_blake3 = upper_trust.molten_bin_blake3.to_ascii_uppercase();
    let upper_bytes = serde_json::to_vec(&upper_trust).expect("serialize");
    super::mantle::admit_measured_with_fs(
        &upper_bytes,
        super::Measurement::SelectedOutput,
        &upper_keys,
        &upper_fixture.fs(),
    )
    .expect_err("uppercase hex must fail closed");
}

#[test]
fn mantle_v2_npkg_v3_rejects_elf64_pf_x_split_brain_and_wx_violations() {
    let valid = build_valid_npkg_v3(b"split-brain-check", 2);
    super::mantle::validate_npkg_v3_bytes(&valid).expect("valid bound container passes");

    let payload_off = u64::from_le_bytes(valid[176..184].try_into().expect("payload_off")) as usize;
    let payload_len = u64::from_le_bytes(valid[184..192].try_into().expect("payload_len")) as usize;
    let slice0_rel =
        u64::from_le_bytes(valid[payload_off + 16 + 8..payload_off + 16 + 16].try_into().expect("s0 off")) as usize;
    let slice0_len =
        u64::from_le_bytes(valid[payload_off + 16 + 16..payload_off + 16 + 24].try_into().expect("s0 len")) as usize;
    let slice0_abs = payload_off + slice0_rel;

    // 1. Split-brain attack: mutate ELF64 PF_X code byte inside NFAT slice 0, then faithfully recompute
    //    slice BLAKE3, payload BLAKE3, artifact BLAKE3, and header BLAKE3 so EVERY hash matches —
    //    leaving ONLY `ELF64 PF_X != exec_text`. MUST fail closed!
    let mut split_brain = valid.clone();
    // ELF64 PF_X starts at p_offset = 4096 inside slice 0.
    split_brain[slice0_abs + 4096] ^= 0xff;
    let new_slice0_b3 = blake3::hash(&split_brain[slice0_abs..slice0_abs + slice0_len]);
    split_brain[payload_off + 16 + 32..payload_off + 16 + 64].copy_from_slice(new_slice0_b3.as_bytes());
    let new_payload_b3 = blake3::hash(&split_brain[payload_off..payload_off + payload_len]);
    split_brain[112..144].copy_from_slice(new_payload_b3.as_bytes());
    split_brain[320..352].copy_from_slice(new_payload_b3.as_bytes());
    reseal_npkg_v3_headers(&mut split_brain);
    let err = format!("{:?}", super::mantle::validate_npkg_v3_bytes(&split_brain).expect_err("split-brain must fail"));
    assert!(err.contains("split-brain"), "expected split-brain diagnostic, got: {err}");

    // 2. W^X violation: mark PT_LOAD(PF_X) as also writable (PF_W | PF_X) and reseal hashes.
    let mut wx_violation = valid.clone();
    let p_flags_off = slice0_abs + 64 + 4;
    wx_violation[p_flags_off..p_flags_off + 4].copy_from_slice(&(1u32 | 2u32 | 4u32).to_le_bytes());
    let new_slice0_b3 = blake3::hash(&wx_violation[slice0_abs..slice0_abs + slice0_len]);
    wx_violation[payload_off + 16 + 32..payload_off + 16 + 64].copy_from_slice(new_slice0_b3.as_bytes());
    let new_payload_b3 = blake3::hash(&wx_violation[payload_off..payload_off + payload_len]);
    wx_violation[112..144].copy_from_slice(new_payload_b3.as_bytes());
    wx_violation[320..352].copy_from_slice(new_payload_b3.as_bytes());
    reseal_npkg_v3_headers(&mut wx_violation);
    let wx_err = format!("{:?}", super::mantle::validate_npkg_v3_bytes(&wx_violation).expect_err("W^X must fail"));
    assert!(wx_err.contains("W^X"), "expected W^X diagnostic, got: {wx_err}");

    // 3. Zeroed `artifact_blake3` bypass: zero bytes [112..144] and reseal extended header digests so
    //    all header/proof hashes still pass. MUST fail closed (no all-zero escape hatch).
    let mut zero_artifact = valid;
    zero_artifact[112..144].fill(0u8);
    reseal_npkg_v3_headers(&mut zero_artifact);
    let zero_err = format!(
        "{:?}",
        super::mantle::validate_npkg_v3_bytes(&zero_artifact).expect_err("all-zero artifact_blake3 must fail")
    );
    assert!(
        zero_err.contains("artifact_blake3"),
        "expected artifact_blake3 mismatch diagnostic, got: {zero_err}"
    );
}

#[test]
fn mantle_v2_dual_generation_source_gate_trust_seals_coexist_on_rollback() {
    let fixture = MantleFixture::new("mantle-v2-dual-gen-rollback", NIX_BIN_PATH, NIX_CA_DIR);
    let trusted_keys = fixture.trusted_pubkeys();

    // Generation A (previous generation) vs Generation B (newly deployed generation).
    let bin_gen_a = fixture.bin_file.with_file_name("molten-gen-a");
    let bin_gen_b = fixture.bin_file.with_file_name("molten-gen-b");
    let bin_gen_c = fixture.bin_file.with_file_name("molten-gen-c-unsealed");
    std::fs::write(&bin_gen_a, b"\x7fELF\x02\x01\x01\x00molten-generation-A").expect("write gen A");
    std::fs::write(&bin_gen_b, b"\x7fELF\x02\x01\x01\x00molten-generation-B").expect("write gen B");
    std::fs::write(&bin_gen_c, b"\x7fELF\x02\x01\x01\x00molten-generation-C").expect("write gen C");

    let hash_a = blake3::hash(b"\x7fELF\x02\x01\x01\x00molten-generation-A");
    let hash_b = blake3::hash(b"\x7fELF\x02\x01\x01\x00molten-generation-B");
    let hash_c = blake3::hash(b"\x7fELF\x02\x01\x01\x00molten-generation-C");
    let pins_hash = blake3::hash(&std::fs::read(&fixture.pins_file).expect("read pins"));

    let gen_a_store_path = "/nix/store/11111111111111111111111111111111-molten-gen-a/bin/molten";
    let gen_b_store_path = "/nix/store/22222222222222222222222222222222-molten-gen-b/bin/molten";
    let trust_a = super::mantle::seal_mantle_trust_from_digests(
        "aspen1",
        gen_a_store_path,
        hash_a,
        &fixture.store_ca_dir,
        pins_hash,
        &fixture.signing_key,
    )
    .expect("seal gen A");
    let trust_b = super::mantle::seal_mantle_trust_from_digests(
        "aspen1",
        gen_b_store_path,
        hash_b,
        &fixture.store_ca_dir,
        pins_hash,
        &fixture.signing_key,
    )
    .expect("seal gen B");

    // Primary `source-gate-trust.json` points to Gen B; companion generation-keyed files exist for
    // both Gen A and Gen B in the same state root.
    let gen_a_file = super::mantle::generation_keyed_trust_filename(hash_a);
    let gen_b_file = super::mantle::generation_keyed_trust_filename(hash_b);
    assert_ne!(gen_a_file, gen_b_file);
    std::fs::write(
        fixture.root_path.join(super::mantle::SOURCE_GATE_TRUST_FILE),
        serde_json::to_vec_pretty(&trust_b).expect("ser B"),
    )
    .expect("write primary B");
    std::fs::write(fixture.root_path.join(&gen_a_file), serde_json::to_vec_pretty(&trust_a).expect("ser A"))
        .expect("write companion A");
    std::fs::write(fixture.root_path.join(&gen_b_file), serde_json::to_vec_pretty(&trust_b).expect("ser B"))
        .expect("write companion B");

    let root = crate::node_state::DirectoryRoot::open(&fixture.root_path).expect("open root");

    // Helper FS mapping a single running binary path per generation check.
    let mut dirs = std::collections::BTreeMap::new();
    dirs.insert(std::path::PathBuf::from(&fixture.store_ca_dir), fixture.ca_dir.clone());

    // 1. Running Gen B admits directly via `source-gate-trust.json`.
    let mut bins_b = std::collections::BTreeMap::new();
    bins_b.insert(std::path::PathBuf::from(gen_b_store_path), bin_gen_b.clone());
    let fs_b = MappedMantleFs {
        dirs: dirs.clone(),
        bins: bins_b,
    };
    let admitted_b = super::mantle::admit_root_with_generation_fallback(
        &root,
        Some(hash_b),
        super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_b,
    )
    .expect("Gen B admits via primary source-gate-trust.json");
    assert!(!admitted_b.gate_ref.is_empty());

    // 2. Rolled back to Gen A: primary `source-gate-trust.json` fails binary mismatch against Gen A, so
    //    fallback seamlessly admits `source-gate-trust.<genA_prefix16>.json`!
    let mut bins_a = std::collections::BTreeMap::new();
    // Map Gen B path to Gen A bytes (simulating running Gen A binary while primary seal names Gen B),
    // and map Gen A path to Gen A bytes so companion seal verifies exact Gen A digest.
    bins_a.insert(std::path::PathBuf::from(gen_b_store_path), bin_gen_a.clone());
    bins_a.insert(std::path::PathBuf::from(gen_a_store_path), bin_gen_a);
    let fs_a = MappedMantleFs {
        dirs: dirs.clone(),
        bins: bins_a,
    };
    let admitted_a = super::mantle::admit_root_with_generation_fallback(
        &root,
        Some(hash_a),
        super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_a,
    )
    .expect("rolled-back Gen A admits via generation-keyed companion seal");
    assert_ne!(admitted_a.binding_ref, admitted_b.binding_ref);

    // 3. Unsealed Gen C still fails closed!
    let mut bins_c = std::collections::BTreeMap::new();
    bins_c.insert(std::path::PathBuf::from(gen_b_store_path), bin_gen_c);
    let fs_c = MappedMantleFs { dirs, bins: bins_c };
    super::mantle::admit_root_with_generation_fallback(
        &root,
        Some(hash_c),
        super::Measurement::SelectedOutput,
        &trusted_keys,
        &fs_c,
    )
    .expect_err("unsealed Gen C must fail closed");
}
