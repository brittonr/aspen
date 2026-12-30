//! Positive and negative daemon tests for canonical `kamacite-preserves-packed-canonical-v2`
//! `source-gate-trust` admission through `noble-admit-core` + `&PinnedTrustRootSet`.
// r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
// r[verify molten.preserves.kamacite_envelope_canonical_v2]

use super::super::types::*;

const TEST_NIX_BIN_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-v2-0.1.0/bin/molten";
const TEST_NIX_CA_DIR: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-noble-fleet-tcb-v2-0.1.0";
const TEST_BUNDLES: [&str; 2] = ["noble-core-v2.npkg", "noble-crypto-v2.npkg"];

struct MappedV2Fs {
    dirs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    bins: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
}

impl MantleFs for MappedV2Fs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        let actual = self.dirs.get(path).ok_or_else(|| super::super::super::invalid("unmapped test CA dir"))?;
        cap_std::fs::Dir::open_ambient_dir(actual, cap_std::ambient_authority()).map_err(crate::failures::Failure::from)
    }

    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
        let actual = self.bins.get(path).ok_or_else(|| super::super::super::invalid("unmapped test binary"))?;
        let file = std::fs::File::open(actual).map_err(crate::failures::Failure::from)?;
        super::super::super::measure::hash_regular_file(file, super::super::super::measure::MAX_EXECUTABLE_BYTES)
    }
}

struct V2Fixture {
    _workspace: crate::test_support::ProcessWorkspace,
    root_path: std::path::PathBuf,
    bin_file: std::path::PathBuf,
    ca_dir: std::path::PathBuf,
    pins_file: std::path::PathBuf,
    legacy_signing_key: ed25519_dalek::SigningKey,
    store_bin_path: String,
    store_ca_dir: String,
}

impl V2Fixture {
    fn new(label: &str) -> Result<Self, String> {
        let workspace = crate::test_support::process_workspace(label).map_err(|e| format!("{e}"))?;
        let root_path = workspace.join("state-root");
        let ca_dir = workspace.join("fleet-tcb-ca");
        std::fs::create_dir_all(&root_path).map_err(|e| format!("{e}"))?;
        std::fs::create_dir_all(&ca_dir).map_err(|e| format!("{e}"))?;

        let bin_file = workspace.join("molten-v2-bin");
        std::fs::write(&bin_file, b"\x7fELF\x02\x01\x01\x00mantle-v2-preserves-test-bin")
            .map_err(|e| format!("{e}"))?;

        let valid_lms = blake3::hash(b"operator-production-lms-root-key-v2").to_hex().to_string();
        let mut bundles_json = Vec::with_capacity(TEST_BUNDLES.len());
        for name in TEST_BUNDLES {
            let npkg_bytes = build_valid_v2_npkg(name.as_bytes(), 2)?;
            let npkg_hash = blake3::hash(&npkg_bytes).to_hex().to_string();
            std::fs::write(ca_dir.join(name), &npkg_bytes).map_err(|e| format!("{e}"))?;
            bundles_json.push(serde_json::json!({
                "filename": name,
                "blake3": npkg_hash,
                "lms_pubkey_blake3": valid_lms,
            }));
        }

        let pins_file = ca_dir.join(FLEET_TCB_PINS_FILE);
        let pins = serde_json::json!({
            "schema": FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "lms_pubkey_blake3": valid_lms,
            "bundles": bundles_json,
        });
        let pins_bytes = serde_json::to_vec_pretty(&pins).map_err(|e| format!("{e}"))?;
        std::fs::write(&pins_file, &pins_bytes).map_err(|e| format!("{e}"))?;

        Ok(Self {
            _workspace: workspace,
            root_path,
            bin_file,
            ca_dir,
            pins_file,
            legacy_signing_key: ed25519_dalek::SigningKey::from_bytes(&[0x42; 32]),
            store_bin_path: String::from(TEST_NIX_BIN_PATH),
            store_ca_dir: String::from(TEST_NIX_CA_DIR),
        })
    }

    fn fs(&self) -> MappedV2Fs {
        MappedV2Fs {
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

    fn legacy_trusted_pubkeys(&self) -> Vec<String> {
        vec![hex::encode(self.legacy_signing_key.verifying_key().to_bytes())]
    }
}

fn pad_to(buf: &mut Vec<u8>, align: usize) {
    let rem = buf.len().checked_rem(align).expect("alignment must be non-zero");
    if rem != 0 {
        buf.resize(buf.len() + (align - rem), 0);
    }
}

fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
    let ehdr_size: usize = 64;
    let phent_size: usize = 56;
    let p_offset: u64 = 4096;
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
    elf[32..40].copy_from_slice(&(ehdr_size as u64).to_le_bytes());
    elf[52..54].copy_from_slice(&(ehdr_size as u16).to_le_bytes());
    elf[54..56].copy_from_slice(&(phent_size as u16).to_le_bytes());
    elf[56..58].copy_from_slice(&1u16.to_le_bytes());

    let ph = &mut elf[ehdr_size..ehdr_size + phent_size];
    ph[0..4].copy_from_slice(&1u32.to_le_bytes());
    ph[4..8].copy_from_slice(&(1u32 | 4u32).to_le_bytes());
    ph[8..16].copy_from_slice(&p_offset.to_le_bytes());
    ph[16..24].copy_from_slice(&p_vaddr.to_le_bytes());
    ph[24..32].copy_from_slice(&p_vaddr.to_le_bytes());
    ph[32..40].copy_from_slice(&(pf_x_code.len() as u64).to_le_bytes());
    ph[40..48].copy_from_slice(&(pf_x_code.len() as u64).to_le_bytes());
    ph[48..56].copy_from_slice(&4096u64.to_le_bytes());
    elf[4096..4096 + pf_x_code.len()].copy_from_slice(pf_x_code);
    elf
}

fn build_valid_v2_npkg(payload_tag: &[u8], entry_count: u32) -> Result<Vec<u8>, String> {
    let tag_hash = *blake3::hash(payload_tag).as_bytes();
    let x86_code: [u8; 8] = [0xb8, tag_hash[0], tag_hash[1], 0x00, 0x00, 0xc3, 0x90, 0x90];
    let arm_code: [u8; 8] = [0x00, 0x00, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6];

    let mut exec_text = vec![0u8; 4096 + arm_code.len()];
    exec_text[0..x86_code.len()].copy_from_slice(&x86_code);
    exec_text[4096..4096 + arm_code.len()].copy_from_slice(&arm_code);

    let sym_count: u32 = 2;
    let sym_entry_size = usize::try_from(NPKG_SYMTAB_ENTRY_SIZE).map_err(|_| String::from("symtab size"))?;
    let mut symtab = vec![0u8; 2 * sym_entry_size];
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

    let x86_elf = build_minimal_elf64(62, &x86_code);
    let arm_elf = build_minimal_elf64(183, &arm_code);
    let nfat_dir_end = NFAT_HEADER_SIZE + 2 * NFAT_RECORD_SIZE;
    let mut payload = vec![0u8; nfat_dir_end];
    payload[0..8].copy_from_slice(NFAT_V1_MAGIC);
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

    let metadata = format!("{{\"tag\":\"{}\"}}", hex::encode(&tag_hash[..8])).into_bytes();
    let count_usize = usize::try_from(entry_count).map_err(|_| String::from("entry_count"))?;
    let dir_end = NPTB_HEADER_SIZE + count_usize * NPTB_ENTRY_SIZE;
    let mut proof_table = Vec::with_capacity(dir_end + count_usize * (NLD1_HEADER_SIZE + 16));
    proof_table.resize(dir_end, 0);
    proof_table[0..8].copy_from_slice(NPTB_V1_MAGIC);
    proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());

    for idx in 0..entry_count {
        pad_to(&mut proof_table, 8);
        let nld1_off = u64::try_from(proof_table.len()).map_err(|_| String::from("nld1_off"))?;
        let mut nld1 = vec![0u8; NLD1_HEADER_SIZE + 8];
        nld1[0..4].copy_from_slice(NLD1_MAGIC);
        nld1[4..6].copy_from_slice(&NLD1_VERSION_V1.to_le_bytes());
        nld1[8..40].copy_from_slice(&[0xab; 32]);
        nld1[40..44].copy_from_slice(&1u32.to_le_bytes());
        nld1[44..48].copy_from_slice(&1u32.to_le_bytes());
        nld1[96..100].copy_from_slice(&idx.to_le_bytes());
        nld1[100..104].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        let mut h = blake3::Hasher::new();
        h.update(NLD1_DIGEST_DOMAIN);
        h.update(&nld1[0..NLD1_HEADER_PREFIX_BYTES]);
        h.update(&nld1[NLD1_HEADER_SIZE..]);
        nld1[NLD1_HEADER_PREFIX_BYTES..NLD1_HEADER_SIZE].copy_from_slice(h.finalize().as_bytes());
        let nld1_b3 = blake3::hash(&nld1);
        proof_table.extend_from_slice(&nld1);

        let idx_usize = usize::try_from(idx).map_err(|_| String::from("idx"))?;
        let rec_off = NPTB_HEADER_SIZE + idx_usize * NPTB_ENTRY_SIZE;
        let rec = &mut proof_table[rec_off..rec_off + NPTB_ENTRY_SIZE];
        rec[128..160].copy_from_slice(nld1_b3.as_bytes());
        rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
        rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
        rec[184..188].copy_from_slice(&NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
    }

    let mut bytes = vec![0u8; NPKG_V3_HEADER_SIZE];
    let symtab_off = u64::try_from(bytes.len()).map_err(|_| String::from("symtab_off"))?;
    bytes.extend_from_slice(&symtab);
    pad_to(&mut bytes, 8);
    let metadata_off = u64::try_from(bytes.len()).map_err(|_| String::from("metadata_off"))?;
    bytes.extend_from_slice(&metadata);
    pad_to(&mut bytes, 4096);
    let payload_off = u64::try_from(bytes.len()).map_err(|_| String::from("payload_off"))?;
    bytes.extend_from_slice(&payload);
    pad_to(&mut bytes, 4096);
    let exec_text_off = u64::try_from(bytes.len()).map_err(|_| String::from("exec_text_off"))?;
    bytes.extend_from_slice(&exec_text);
    pad_to(&mut bytes, 8);
    let proof_table_offset = u64::try_from(bytes.len()).map_err(|_| String::from("proof_table_offset"))?;
    let proof_table_len = u64::try_from(proof_table.len()).map_err(|_| String::from("proof_table_len"))?;
    bytes.extend_from_slice(&proof_table);

    let flags = NPKG_FLAG_HAS_EXEC_TEXT | NPKG_FLAG_ELF_EXEC | NPKG_FLAG_FAT_MULTI_ISA | NPKG_FLAG_HAS_PROOF_TABLE;
    bytes[0..8].copy_from_slice(NPKG_V3_MAGIC);
    bytes[8..12].copy_from_slice(&NPKG_VERSION_V3.to_le_bytes());
    bytes[12..16].copy_from_slice(&flags.to_le_bytes());
    let payload_b3 = blake3::hash(&payload);
    bytes[112..144].copy_from_slice(payload_b3.as_bytes());
    bytes[144..152].copy_from_slice(&symtab_off.to_le_bytes());
    bytes[152..156].copy_from_slice(&sym_count.to_le_bytes());
    bytes[156..160].copy_from_slice(&NPKG_SYMTAB_ENTRY_SIZE.to_le_bytes());
    bytes[160..168].copy_from_slice(&metadata_off.to_le_bytes());
    bytes[168..176].copy_from_slice(&(metadata.len() as u64).to_le_bytes());
    bytes[176..184].copy_from_slice(&payload_off.to_le_bytes());
    bytes[184..192].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes[192..200].copy_from_slice(&exec_text_off.to_le_bytes());
    bytes[200..208].copy_from_slice(&(exec_text.len() as u64).to_le_bytes());
    let total_file_len = u64::try_from(bytes.len()).map_err(|_| String::from("total_len"))?;
    bytes[240..248].copy_from_slice(&total_file_len.to_le_bytes());
    bytes[256..288].copy_from_slice(blake3::hash(&symtab).as_bytes());
    bytes[288..320].copy_from_slice(blake3::hash(&metadata).as_bytes());
    bytes[320..352].copy_from_slice(payload_b3.as_bytes());
    bytes[352..384].copy_from_slice(blake3::hash(&exec_text).as_bytes());
    bytes[512..520].copy_from_slice(&proof_table_offset.to_le_bytes());
    bytes[520..528].copy_from_slice(&proof_table_len.to_le_bytes());
    bytes[528..532].copy_from_slice(&entry_count.to_le_bytes());
    bytes[532..536].copy_from_slice(&256u32.to_le_bytes());
    bytes[536..540].copy_from_slice(&NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());

    let table_start = usize::try_from(proof_table_offset).map_err(|_| String::from("table_start"))?;
    let table_len = usize::try_from(proof_table_len).map_err(|_| String::from("table_len"))?;
    let table_hash = blake3::hash(&bytes[table_start..table_start + table_len]);
    bytes[544..576].copy_from_slice(table_hash.as_bytes());
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bytes[512..576]);
    bytes[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let hdr_hash = blake3::hash(&bytes[0..480]);
    bytes[480..512].copy_from_slice(hdr_hash.as_bytes());
    Ok(bytes)
}

fn compiled_operator_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[0x51; 32])
}

fn compiled_operator_anchors() -> &'static [molten_authority_shell::noble_admit::CompiledTrustAnchor] {
    static PUBKEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    static ANCHORS: std::sync::OnceLock<[molten_authority_shell::noble_admit::CompiledTrustAnchor; 1]> =
        std::sync::OnceLock::new();
    ANCHORS.get_or_init(|| {
        let pk = PUBKEY.get_or_init(|| compiled_operator_key().verifying_key().to_bytes());
        [molten_authority_shell::noble_admit::CompiledTrustAnchor {
            label: "daemon-test-compiled-tcb-root",
            ed25519_public_key: pk,
        }]
    })
}

fn seal_v2_for_fixture(
    fixture: &V2Fixture,
    bin_path: &str,
    bin_hash: blake3::Hash,
    signing_key: &ed25519_dalek::SigningKey,
) -> Result<Vec<u8>, String> {
    let pins_bytes = std::fs::read(&fixture.pins_file).map_err(|e| format!("{e}"))?;
    let pins_hash = blake3::hash(&pins_bytes);
    let bin_hex = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(bin_hash.to_hex().as_str())
        .map_err(|e| format!("{e}"))?;
    let pins_hex = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(pins_hash.to_hex().as_str())
        .map_err(|e| format!("{e}"))?;
    let envelope = molten_authority_shell::noble_admit::sign_and_seal_source_gate_trust_envelope(
        molten_authority_shell::noble_admit::SourceGateTrustSignInput {
            host: "aspen-daemon-v2",
            molten_bin_path: bin_path,
            molten_bin_blake3: bin_hex,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_blake3: pins_hex,
        },
        signing_key,
    )
    .map_err(|e| format!("{e}"))?;
    Ok(envelope.to_canonical_bytes())
}

#[test]
fn daemon_v2_admits_pinned_compiled_and_attested_roots_and_denies_self_signed_and_tampered() {
    let fixture = V2Fixture::new("daemon-v2-pinned").expect("create fixture");
    let operator_key = compiled_operator_key();
    let attacker_key = ed25519_dalek::SigningKey::from_bytes(&[0x9a; 32]);
    let child_store_key = ed25519_dalek::SigningKey::from_bytes(&[0x63; 32]);
    let pinned_set: molten_authority_shell::noble_admit::PinnedTrustRootSet =
        molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(compiled_operator_anchors())
            .expect("compiled operator root set");

    let bin_bytes = std::fs::read(&fixture.bin_file).expect("read bin");
    let bin_hash = blake3::hash(&bin_bytes);

    // 1. Positive: valid canonical Preserves v2 envelope signed by compiled operator root ADMITS.
    let valid_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &operator_key).expect("seal valid");
    let accepted = super::admit_v2_envelope_with_fs(
        &valid_wire,
        super::super::super::Measurement::SelectedOutput,
        &pinned_set,
        &fixture.fs(),
    )
    .expect("pinned compiled root must admit valid v2 envelope");
    assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&valid_wire));
    let gate_text = crate::codec::to_text(&accepted.gate_value).expect("render gate");
    assert!(
        gate_text.contains(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        "{gate_text}"
    );
    assert!(gate_text.contains("<asymmetric_signature_verified #t>"), "{gate_text}");
    assert!(gate_text.contains("<legacy_json_fallback_used #f>"), "{gate_text}");
    assert!(gate_text.contains("<nld1_cic_replayed #f>"), "{gate_text}");
    assert!(gate_text.contains("<lms_signature_verified #f>"), "{gate_text}");

    // 2. Positive: CurrentProcess measurement admits when sealed with /proc/self/exe hash.
    let proc_hash = super::super::super::measure::executing_hash().expect("executing hash");
    let proc_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, proc_hash, &operator_key).expect("seal proc");
    super::admit_v2_envelope_with_fs(
        &proc_wire,
        super::super::super::Measurement::CurrentProcess,
        &pinned_set,
        &fixture.fs(),
    )
    .expect("CurrentProcess measurement must admit valid v2 envelope");

    // 3. Positive: attested-store child key delegated by compiled parent anchor ADMITS.
    let delegation = molten_authority_shell::noble_admit::sign_and_seal_store_anchor_attestation_envelope(
        "daemon-attested-store-root",
        child_store_key.verifying_key().to_bytes(),
        &operator_key,
    )
    .expect("seal delegation");
    let delegated_set = molten_authority_shell::noble_admit::build_pinned_trust_root_set_with_attested_stores(
        compiled_operator_anchors(),
        &[delegation.canonical_bytes()],
    )
    .expect("build delegated pinned set");
    let child_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &child_store_key).expect("seal child");
    super::admit_v2_envelope_with_fs(
        &child_wire,
        super::super::super::Measurement::SelectedOutput,
        &delegated_set,
        &fixture.fs(),
    )
    .expect("attested-store delegated root must admit valid v2 envelope");

    // 4. Negative: self-signed attacker envelope carrying attacker's own valid pubkey + sig DENIES.
    let self_signed_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &attacker_key).expect("seal attacker");
    let self_signed_err = format!(
        "{:?}",
        super::admit_v2_envelope_with_fs(
            &self_signed_wire,
            super::super::super::Measurement::SelectedOutput,
            &pinned_set,
            &fixture.fs()
        )
        .expect_err("self-signed attacker v2 envelope must deny fail-closed")
    );
    assert!(
        self_signed_err.contains("noble-admit-core admission denied"),
        "expected noble-admit denial, got: {self_signed_err}"
    );

    // 5. Negative: forged signature claiming operator pubkey but signed by attacker DENIES.
    let pins_bytes = std::fs::read(&fixture.pins_file).expect("read pins");
    let mut forged_claims = molten_authority_shell::noble_admit::SourceGateTrustClaims {
        host: String::from("aspen-daemon-v2"),
        molten_bin_path: fixture.store_bin_path.clone(),
        molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(
            bin_hash.to_hex().as_str(),
        )
        .expect("bin hex"),
        fleet_tcb_ca_dir: fixture.store_ca_dir.clone(),
        fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(
            blake3::hash(&pins_bytes).to_hex().as_str(),
        )
        .expect("pins hex"),
        claimed_signer_pubkey: operator_key.verifying_key().to_bytes(),
        signature: vec![0_u8; 64],
    };
    let forged_sig = ed25519_dalek::Signer::sign(&attacker_key, &forged_claims.canonical_signing_bytes());
    forged_claims.signature = forged_sig.to_bytes().to_vec();
    let forged_env = molten_authority_shell::noble_admit::seal_source_gate_trust_envelope(&forged_claims)
        .expect("seal forged claims");
    super::admit_v2_envelope_with_fs(
        forged_env.canonical_bytes(),
        super::super::super::Measurement::SelectedOutput,
        &pinned_set,
        &fixture.fs(),
    )
    .expect_err("forged signature under pinned pubkey must deny fail-closed");

    // 6. Negative: 1-bit wire tamper DENIES.
    let mut tampered_wire = valid_wire.clone();
    let tail = tampered_wire.len().saturating_sub(2);
    tampered_wire[tail] ^= 0x01;
    super::admit_v2_envelope_with_fs(
        &tampered_wire,
        super::super::super::Measurement::SelectedOutput,
        &pinned_set,
        &fixture.fs(),
    )
    .expect_err("1-bit wire tamper must deny fail-closed");

    // 7. Negative: raw legacy JSON fed into v2 admission DENIES fail-closed.
    let pins_hash = blake3::hash(&pins_bytes);
    let legacy_trust = super::seal_mantle_trust_from_digests(
        &super::TrustDigestInputs {
            host: "aspen-daemon-v2",
            molten_bin_path: &fixture.store_bin_path,
            molten_bin_hash: bin_hash,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_hash: pins_hash,
        },
        &fixture.legacy_signing_key,
    )
    .expect("seal legacy");
    let legacy_json = serde_json::to_vec(&legacy_trust).expect("serialize legacy json");
    super::admit_v2_envelope_with_fs(
        &legacy_json,
        super::super::super::Measurement::SelectedOutput,
        &pinned_set,
        &fixture.fs(),
    )
    .expect_err("legacy JSON must deny in v2 admission");

    // 8. Negative: empty production compiled anchor table fails closed honestly.
    super::load_compiled_pinned_trust_root_set().expect_err("empty COMPILED_TCB_TRUST_ANCHORS must fail closed");
}

#[test]
fn daemon_v2_dual_generation_rollback_and_explicit_legacy_json_gate() {
    let fixture = V2Fixture::new("daemon-v2-rollback").expect("create fixture");
    let operator_key = compiled_operator_key();
    let pinned_set =
        molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(compiled_operator_anchors())
            .expect("compiled operator root set");

    let bin_gen_a = fixture.bin_file.with_file_name("molten-v2-gen-a");
    let bin_gen_b = fixture.bin_file.with_file_name("molten-v2-gen-b");
    let bin_gen_c = fixture.bin_file.with_file_name("molten-v2-gen-c-unsealed");
    let bytes_a = b"\x7fELF\x02\x01\x01\x00molten-v2-generation-A";
    let bytes_b = b"\x7fELF\x02\x01\x01\x00molten-v2-generation-B";
    let bytes_c = b"\x7fELF\x02\x01\x01\x00molten-v2-generation-C";
    std::fs::write(&bin_gen_a, bytes_a).expect("write gen A");
    std::fs::write(&bin_gen_b, bytes_b).expect("write gen B");
    std::fs::write(&bin_gen_c, bytes_c).expect("write gen C");

    let hash_a = blake3::hash(bytes_a);
    let hash_b = blake3::hash(bytes_b);
    let hash_c = blake3::hash(bytes_c);

    let gen_a_path = "/nix/store/11111111111111111111111111111111-molten-v2-a/bin/molten";
    let gen_b_path = "/nix/store/22222222222222222222222222222222-molten-v2-b/bin/molten";
    let wire_a = seal_v2_for_fixture(&fixture, gen_a_path, hash_a, &operator_key).expect("seal A");
    let wire_b = seal_v2_for_fixture(&fixture, gen_b_path, hash_b, &operator_key).expect("seal B");

    let gen_a_v2_file = super::generation_keyed_trust_v2_filename(hash_a);
    let gen_b_v2_file = super::generation_keyed_trust_v2_filename(hash_b);
    assert_ne!(gen_a_v2_file, gen_b_v2_file);
    std::fs::write(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE), &wire_b)
        .expect("write primary v2");
    std::fs::write(fixture.root_path.join(&gen_a_v2_file), &wire_a).expect("write companion A v2");
    std::fs::write(fixture.root_path.join(&gen_b_v2_file), &wire_b).expect("write companion B v2");

    let root = crate::node_state::DirectoryRoot::open(&fixture.root_path).expect("open root");
    let dirs =
        std::collections::BTreeMap::from([(std::path::PathBuf::from(&fixture.store_ca_dir), fixture.ca_dir.clone())]);

    // 1. Gen B admits directly via `source-gate-trust.v2.preserves`.
    let fs_b = MappedV2Fs {
        dirs: dirs.clone(),
        bins: std::collections::BTreeMap::from([(std::path::PathBuf::from(gen_b_path), bin_gen_b)]),
    };
    let admitted_b = super::admit_root_v2_with_generation_fallback(
        &root,
        &super::V2FallbackContext {
            current_bin_hash: Some(hash_b),
            measurement: super::super::super::Measurement::SelectedOutput,
            pinned_roots: &pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_b,
    )
    .expect("Gen B admits via primary v2 envelope");

    // 2. Rolled back to Gen A: primary v2 fails binary mismatch, generation-keyed v2 admits.
    let fs_a = MappedV2Fs {
        dirs: dirs.clone(),
        bins: std::collections::BTreeMap::from([
            (std::path::PathBuf::from(gen_b_path), bin_gen_a.clone()),
            (std::path::PathBuf::from(gen_a_path), bin_gen_a),
        ]),
    };
    let admitted_a = super::admit_root_v2_with_generation_fallback(
        &root,
        &super::V2FallbackContext {
            current_bin_hash: Some(hash_a),
            measurement: super::super::super::Measurement::SelectedOutput,
            pinned_roots: &pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_a,
    )
    .expect("Gen A admits via companion v2 envelope");
    assert_ne!(admitted_a.binding_ref, admitted_b.binding_ref);

    // 3. Unsealed Gen C fails closed.
    let fs_c = MappedV2Fs {
        dirs,
        bins: std::collections::BTreeMap::from([(std::path::PathBuf::from(gen_b_path), bin_gen_c)]),
    };
    super::admit_root_v2_with_generation_fallback(
        &root,
        &super::V2FallbackContext {
            current_bin_hash: Some(hash_c),
            measurement: super::super::super::Measurement::SelectedOutput,
            pinned_roots: &pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_c,
    )
    .expect_err("unsealed Gen C must fail closed");

    // 4. Explicit legacy JSON rollback gating: `None` fails closed, `Some(&keys)` admits rollback.
    std::fs::remove_file(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE))
        .expect("remove primary v2");
    std::fs::remove_file(fixture.root_path.join(&gen_a_v2_file)).expect("remove gen A v2");
    let pins_hash = blake3::hash(&std::fs::read(&fixture.pins_file).expect("read pins"));
    let legacy_trust_a = super::seal_mantle_trust_from_digests(
        &super::TrustDigestInputs {
            host: "aspen-daemon-v2",
            molten_bin_path: gen_a_path,
            molten_bin_hash: hash_a,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_hash: pins_hash,
        },
        &fixture.legacy_signing_key,
    )
    .expect("seal legacy A");
    let legacy_bytes = serde_json::to_vec_pretty(&legacy_trust_a).expect("serialize legacy A");
    std::fs::write(fixture.root_path.join(SOURCE_GATE_TRUST_FILE), &legacy_bytes).expect("write legacy primary");
    std::fs::write(fixture.root_path.join(super::generation_keyed_trust_filename(hash_a)), &legacy_bytes)
        .expect("write legacy companion");

    super::admit_root_v2_with_generation_fallback(
        &root,
        &super::V2FallbackContext {
            current_bin_hash: Some(hash_a),
            measurement: super::super::super::Measurement::SelectedOutput,
            pinned_roots: &pinned_set,
            legacy_rollback_keys: None,
        },
        &fs_a,
    )
    .expect_err("legacy JSON must fail closed when legacy rollback is disabled");
    let legacy_keys = fixture.legacy_trusted_pubkeys();
    super::admit_root_v2_with_generation_fallback(
        &root,
        &super::V2FallbackContext {
            current_bin_hash: Some(hash_a),
            measurement: super::super::super::Measurement::SelectedOutput,
            pinned_roots: &pinned_set,
            legacy_rollback_keys: Some(&legacy_keys),
        },
        &fs_a,
    )
    .expect("legacy JSON admits only when explicitly gated for $PREV_GEN rollback");
}

#[test]
fn load_measured_discovers_v2_only_state_root_without_legacy_json() {
    let fixture = V2Fixture::new("daemon-v2-load-measured").expect("create fixture");
    let operator_key = compiled_operator_key();
    let attacker_key = ed25519_dalek::SigningKey::from_bytes(&[0x9d; 32]);
    let pinned_set =
        molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(compiled_operator_anchors())
            .expect("compiled operator root set");

    let bin_bytes = std::fs::read(&fixture.bin_file).expect("read bin");
    let bin_hash = blake3::hash(&bin_bytes);
    let valid_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &operator_key).expect("seal valid");

    // Write ONLY `source-gate-trust.v2.preserves` (no legacy `source-gate-trust.json`).
    std::fs::write(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE), &valid_wire)
        .expect("write v2 only");
    assert!(!fixture.root_path.join(SOURCE_GATE_TRUST_FILE).exists());

    let root = crate::node_state::DirectoryRoot::open_existing(&fixture.root_path).expect("open root");

    // 1. Live `load_measured` discovers the v2-only file and fails closed on empty compiled anchors
    //    (NOT "missing source-gate-trust.json").
    let live_err = format!(
        "{:?}",
        super::super::super::admission::load_measured(&root, super::super::super::Measurement::SelectedOutput)
            .expect_err("empty COMPILED_TCB_TRUST_ANCHORS must fail closed")
    );
    assert!(
        live_err.contains("compiled TCB PinnedTrustRootSet unavailable"),
        "expected compiled-anchor denial for v2-only root, got: {live_err}"
    );

    // 2. With compiled `PinnedTrustRootSet`, `load_measured_with_v2_roots` admits v2-only root without
    //    any legacy JSON or legacy pubkey env/files!
    let accepted = super::super::super::admission::load_measured_with_v2_roots(
        &root,
        super::super::super::Measurement::SelectedOutput,
        Some(&pinned_set),
        &fixture.fs(),
    )
    .expect("load_measured_with_v2_roots must admit v2-only state root");
    assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&valid_wire));

    // 3. Generation-keyed `.v2.preserves` ONLY on CurrentProcess admits through
    //    `load_measured_with_v2_roots`.
    std::fs::remove_file(fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE))
        .expect("remove primary v2");
    let proc_hash = super::super::super::measure::executing_hash().expect("executing hash");
    let proc_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, proc_hash, &operator_key).expect("seal proc");
    let gen_v2_file = super::generation_keyed_trust_v2_filename(proc_hash);
    std::fs::write(fixture.root_path.join(&gen_v2_file), &proc_wire).expect("write gen v2");
    super::super::super::admission::load_measured_with_v2_roots(
        &root,
        super::super::super::Measurement::CurrentProcess,
        Some(&pinned_set),
        &fixture.fs(),
    )
    .expect("load_measured_with_v2_roots must admit generation-keyed v2-only rollback root");

    // 4. Self-signed attacker `.v2.preserves` in a v2-only root DENIES through
    //    `load_measured_with_v2_roots`.
    let attacker_wire =
        seal_v2_for_fixture(&fixture, &fixture.store_bin_path, bin_hash, &attacker_key).expect("seal attacker");
    std::fs::write(
        fixture.root_path.join(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
        &attacker_wire,
    )
    .expect("write attacker v2");
    super::super::super::admission::load_measured_with_v2_roots(
        &root,
        super::super::super::Measurement::SelectedOutput,
        Some(&pinned_set),
        &fixture.fs(),
    )
    .expect_err("self-signed attacker v2 envelope must deny through load_measured_with_v2_roots");
}
