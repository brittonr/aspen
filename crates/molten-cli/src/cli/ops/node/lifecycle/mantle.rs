//! `molten node seal-mantle-trust` & `molten node verify-mantle-trust`: seal and verify
//! `kamacite-preserves-packed-canonical-v2` `source-gate-trust` `vein_envelope` records pinned
//! strictly to [`PinnedTrustRoot`], with strictly read-only non-admitting `--legacy-audit`.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

use molten::delegation::noble_admit::AdmittedSourceGateTrust;
use molten::delegation::noble_admit::LegacyAuditDiagnostic;
use molten::delegation::noble_admit::PinnedTrustRootSet;
use molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE;
use molten::delegation::noble_admit::SourceGateTrustSignInput;
use molten::delegation::noble_admit::audit_legacy_source_gate_trust_json_only;
use molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope;
use molten::delegation::noble_admit::verify_source_gate_trust_ed25519_with_set;
use molten_preserves_core::kamacite_v2::CanonicalBlake3Hex;
use molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2;
use molten_preserves_core::kamacite_v2::MAX_VEIN_ENVELOPE_BYTES;
use molten_preserves_core::kamacite_v2::VeinEnvelope;

const SIGNING_KEY_MAX_BYTES: u64 = 256;
const OWNER_ONLY_KEY_MODE: u32 = 0o600;

pub(crate) fn seal_mantle_trust(input: super::super::command::base::SealMantleTrust) -> molten::failures::Result<()> {
    let super::super::command::base::SealMantleTrust {
        host,
        molten_bin,
        fleet_tcb_ca_dir,
        signing_key_file,
        generate_key,
        out,
    } = input;

    let molten_bin_path = match molten_bin {
        Some(path) => path,
        None => std::fs::canonicalize("/proc/self/exe").map_err(molten::failures::Failure::from)?,
    };

    let signing_key = load_or_generate_signing_key(&signing_key_file, generate_key)?;
    let validated =
        molten::daemon_core::seal_mantle_trust_paths(&host, &molten_bin_path, &fleet_tcb_ca_dir, &signing_key)?;
    let molten_bin_blake3 = CanonicalBlake3Hex::parse_bare(&validated.molten_bin_blake3).map_err(|error| {
        molten::failures::Failure::invalid_harness(format!("non-canonical molten_bin_blake3: {error}"))
    })?;
    let fleet_tcb_pins_blake3 = CanonicalBlake3Hex::parse_bare(&validated.fleet_tcb_pins_blake3).map_err(|error| {
        molten::failures::Failure::invalid_harness(format!("non-canonical fleet_tcb_pins_blake3: {error}"))
    })?;

    let envelope = sign_and_seal_source_gate_trust_envelope(
        SourceGateTrustSignInput {
            host: &validated.host,
            molten_bin_path: &validated.molten_bin_path,
            molten_bin_blake3,
            fleet_tcb_ca_dir: &validated.fleet_tcb_ca_dir,
            fleet_tcb_pins_blake3,
        },
        &signing_key,
    )
    .map_err(|error| {
        molten::failures::Failure::invalid_harness(format!("seal source-gate-trust v2 envelope: {error}"))
    })?;

    let wire = envelope.canonical_bytes();
    let out_name = out
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("seal-mantle-trust --out must have a UTF-8 leaf"))?;
    let prefix16 = &validated.molten_bin_blake3[..16];

    let v2_out_path = if out_name.ends_with(".json") {
        // Keep legacy JSON + `$PREV_GEN` rollback companion in sync with the node daemon
        // (`src/node/source-binding/mantle/admission.rs`) while emitting the canonical Preserves v2
        // `vein_envelope` alongside it so node startup and rollback never break.
        let mut rendered_json = serde_json::to_string_pretty(&validated)
            .map_err(|error| molten::failures::Failure::invalid_harness(format!("serialize mantle trust: {error}")))?;
        rendered_json.push('\n');
        write_atomic(&out, rendered_json.as_bytes())?;

        if out_name == molten::daemon_core::SOURCE_GATE_TRUST_FILE
            && let Ok(bin_bytes) = hex::decode(&validated.molten_bin_blake3)
            && let Ok(arr) = <[u8; 32]>::try_from(bin_bytes)
        {
            let legacy_companion_name =
                molten::daemon_core::generation_keyed_trust_filename(blake3::Hash::from_bytes(arr));
            write_atomic(&out.with_file_name(legacy_companion_name), rendered_json.as_bytes())?;
        }

        let v2_sibling_name = if out_name == molten::daemon_core::SOURCE_GATE_TRUST_FILE {
            String::from(SOURCE_GATE_TRUST_V2_FILE)
        } else {
            format!("{}.v2.preserves", out_name.trim_end_matches(".json"))
        };
        let v2_sibling_path = out.with_file_name(v2_sibling_name);
        write_atomic(&v2_sibling_path, wire)?;
        if out_name == molten::daemon_core::SOURCE_GATE_TRUST_FILE {
            write_atomic(&out.with_file_name(format!("source-gate-trust.{prefix16}.v2.preserves")), wire)?;
        }
        v2_sibling_path
    } else if out_name.ends_with(".preserves") {
        write_atomic(&out, wire)?;
        if out_name == SOURCE_GATE_TRUST_V2_FILE {
            write_atomic(&out.with_file_name(format!("source-gate-trust.{prefix16}.v2.preserves")), wire)?;
        }
        out.clone()
    } else {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "seal-mantle-trust --out `{}` must end with `.json` (daemon-compatible + sibling `.v2.preserves`) or \
             `.preserves` (canonical v2 envelope only)",
            out.display()
        )));
    };

    println!("{}", format_public_summary(&validated, &envelope, &out, &v2_out_path));
    Ok(())
}

pub(crate) fn verify_mantle_trust(
    input: super::super::command::base::VerifyMantleTrust,
) -> molten::failures::Result<()> {
    let bytes = read_bounded_trust_file(&input.trust)?;
    if input.legacy_audit {
        let diag = audit_legacy_mantle_trust_readonly(&bytes);
        println!("{}", format_legacy_audit_summary(&diag, &input.trust));
        return Err(molten::failures::Failure::invalid_harness(
            "source-gate-trust --legacy-audit is strictly read-only and never admits trust",
        ));
    }
    Err(molten::failures::Failure::invalid_harness(
        "source-gate-trust verification requires a compiled or attested PinnedTrustRoot; pass --legacy-audit for \
         read-only non-admitting JSON inspection",
    ))
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against an externally supplied [`PinnedTrustRootSet`] using Ed25519 `verify_strict`.
pub fn verify_mantle_trust_file_with_roots(
    path: &std::path::Path,
    pinned_roots: &PinnedTrustRootSet,
    legacy_audit: bool,
) -> molten::failures::Result<AdmittedSourceGateTrust> {
    let bytes = read_bounded_trust_file(path)?;
    if legacy_audit {
        let diag = audit_legacy_mantle_trust_readonly(&bytes);
        return Err(molten::failures::Failure::invalid_harness(format!(
            "source-gate-trust --legacy-audit is strictly read-only (is_admitted={} raw_bytes_blake3={})",
            diag.is_admitted,
            diag.raw_bytes_blake3.as_hex()
        )));
    }
    verify_source_gate_trust_ed25519_with_set(&bytes, pinned_roots)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("source-gate-trust v2 denied: {error}")))
}

/// Strictly read-only, non-admitting diagnostic inspection of legacy JSON bytes.
pub(crate) fn audit_legacy_mantle_trust_readonly(raw_bytes: &[u8]) -> LegacyAuditDiagnostic {
    audit_legacy_source_gate_trust_json_only(raw_bytes)
}

fn read_bounded_trust_file(path: &std::path::Path) -> molten::failures::Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_VEIN_ENVELOPE_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > MAX_VEIN_ENVELOPE_BYTES {
        return Err(molten::failures::Failure::invalid_harness(
            "source-gate-trust file exceeds maximum canonical vein_envelope byte bound",
        ));
    }
    Ok(bytes)
}

fn format_legacy_audit_summary(diag: &LegacyAuditDiagnostic, path: &std::path::Path) -> String {
    format!(
        "node verify-mantle-trust mode=legacy-audit is_admitted={} is_utf8_json_object={} byte_len={} raw_bytes_blake3={} path={}",
        diag.is_admitted,
        diag.is_utf8_json_object,
        diag.byte_len,
        diag.raw_bytes_blake3.as_hex(),
        path.display()
    )
}

fn format_public_summary(
    trust: &molten::daemon_core::MantleTrust,
    envelope: &VeinEnvelope,
    out: &std::path::Path,
    v2_out: &std::path::Path,
) -> String {
    format!(
        "node seal-mantle-trust format={} schema={} host={} molten_bin_blake3={} fleet_tcb_pins_blake3={} \
         ed25519_public_key={} envelope_digest={} out={} v2_out={}",
        KAMACITE_PRESERVES_FORMAT_V2,
        envelope.schema_id(),
        trust.host,
        trust.molten_bin_blake3,
        trust.fleet_tcb_pins_blake3,
        trust.ed25519_public_key,
        envelope.envelope_digest().as_hex(),
        out.display(),
        v2_out.display()
    )
}

fn load_or_generate_signing_key(
    path: &std::path::Path,
    generate_key: bool,
) -> molten::failures::Result<ed25519_dalek::SigningKey> {
    if path.try_exists().map_err(molten::failures::Failure::from)? {
        let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(file, SIGNING_KEY_MAX_BYTES + 1), &mut bytes)
            .map_err(molten::failures::Failure::from)?;
        if bytes.len() as u64 > SIGNING_KEY_MAX_BYTES {
            return Err(molten::failures::Failure::invalid_harness("signing key file exceeds maximum expected size"));
        }
        let seed = molten::daemon_core::parse_ed25519_seed(&bytes)?;
        return Ok(ed25519_dalek::SigningKey::from_bytes(&seed));
    }

    if !generate_key {
        return Err(molten::failures::Failure::invalid_harness(
            "signing key file does not exist; pass --generate-key to generate a fresh 0600 Ed25519 seed",
        ));
    }

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }

    let seed = molten::daemon_core::generate_ed25519_seed()?;

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, OWNER_ONLY_KEY_MODE);
    let mut file = options.open(path).map_err(molten::failures::Failure::from)?;
    std::io::Write::write_all(&mut file, &seed).map_err(molten::failures::Failure::from)?;
    file.sync_all().map_err(molten::failures::Failure::from)?;
    Ok(ed25519_dalek::SigningKey::from_bytes(&seed))
}

fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> molten::failures::Result<()> {
    let Some(name) = path.file_name() else {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "output path {} has no file name",
            path.display()
        )));
    };
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }
    let nonce = molten::daemon_core::random_staging_nonce()?;
    let mut staging_name = std::ffi::OsString::from(".");
    staging_name.push(name);
    staging_name.push(format!(".staging.{}", hex::encode(nonce)));
    let staging = path.with_file_name(staging_name);

    let write_result = (|| -> molten::failures::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
            .map_err(molten::failures::Failure::from)?;
        std::io::Write::write_all(&mut file, bytes).map_err(molten::failures::Failure::from)?;
        file.sync_all().map_err(molten::failures::Failure::from)?;
        drop(file);
        std::fs::rename(&staging, path).map_err(molten::failures::Failure::from)
    })();
    if let Err(err) = write_result {
        if let Err(cleanup_err) = std::fs::remove_file(&staging)
            && cleanup_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "{err}; additionally failed to clean up staging file {}: {cleanup_err}",
                staging.display()
            )));
        }
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[derive(clap::Parser)]
    struct Harness {
        #[command(subcommand)]
        command: super::super::super::command::Top,
    }

    fn build_minimal_elf64(e_machine: u16, pf_x_code: &[u8]) -> Vec<u8> {
        let ehdr_size: usize = 64;
        let phent_size: usize = 56;
        let p_offset_usize: usize = 4096;
        let p_offset: u64 = 4096;
        let p_vaddr: u64 = 0x40_1000;
        let mut elf = vec![0u8; p_offset_usize + pf_x_code.len()];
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

        elf[p_offset_usize..p_offset_usize + pf_x_code.len()].copy_from_slice(pf_x_code);
        elf
    }

    fn sample_npkg_v3_bytes(tag: &[u8]) -> Vec<u8> {
        let entry_count_usize: usize = 2;
        let entry_count: u32 = 2;
        let tag_hash = *blake3::hash(tag).as_bytes();
        let x86_code: [u8; 8] = [0xb8, tag_hash[0], tag_hash[1], 0x00, 0x00, 0xc3, 0x90, 0x90];
        let arm_code: [u8; 8] = [0x00, 0x00, 0x80, 0xd2, 0xc0, 0x03, 0x5f, 0xd6];

        let mut exec_text = vec![0u8; 4096 + arm_code.len()];
        exec_text[0..x86_code.len()].copy_from_slice(&x86_code);
        exec_text[4096..4096 + arm_code.len()].copy_from_slice(&arm_code);

        let sym_count_usize: usize = 2;
        let sym_count: u32 = 2;
        let symtab_entry_size =
            usize::try_from(molten::daemon_core::NPKG_SYMTAB_ENTRY_SIZE).expect("NPKG_SYMTAB_ENTRY_SIZE fits in usize");
        let mut symtab = vec![0u8; sym_count_usize * symtab_entry_size];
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

        let x86_elf = build_minimal_elf64(62, &x86_code);
        let arm_elf = build_minimal_elf64(183, &arm_code);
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

        let mut bytes = vec![0u8; molten::daemon_core::NPKG_V3_HEADER_SIZE];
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
        let proof_table_blake3 = blake3::hash(&proof_table);
        bytes.extend_from_slice(&proof_table);

        bytes[512..520].copy_from_slice(&proof_table_offset.to_le_bytes());
        bytes[520..528].copy_from_slice(&proof_table_len.to_le_bytes());
        bytes[528..532].copy_from_slice(&entry_count.to_le_bytes());
        bytes[532..536].copy_from_slice(&(molten::daemon_core::NPTB_ENTRY_SIZE as u32).to_le_bytes());
        bytes[536..540].copy_from_slice(&molten::daemon_core::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
        bytes[540..544].copy_from_slice(&0u32.to_le_bytes());
        bytes[544..576].copy_from_slice(proof_table_blake3.as_bytes());

        let mut ext_hasher = blake3::Hasher::new();
        ext_hasher.update(molten::daemon_core::NPKG_V3_EXT_HDR_DOMAIN);
        ext_hasher.update(&bytes[512..576]);
        let ext_hdr_blake3 = ext_hasher.finalize();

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
        bytes[152..156].copy_from_slice(&sym_count.to_le_bytes());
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
        bytes
    }

    fn write_pins(ca_dir: &std::path::Path) -> Vec<u8> {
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
        bytes
    }

    fn fixed_mantle_test_signing_key() -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[0x42_u8; 32])
    }

    fn fixed_mantle_pinned_root_set() -> molten::delegation::noble_admit::PinnedTrustRootSet {
        static PINNED_OPERATOR_PK: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
        let pinned_pk = PINNED_OPERATOR_PK.get_or_init(|| fixed_mantle_test_signing_key().verifying_key().to_bytes());
        let pinned_root = molten::delegation::noble_admit::PinnedTrustRoot::from_compiled_anchor(
            "cli-mantle-test-operator",
            pinned_pk,
        )
        .expect("compiled anchor");
        molten::delegation::noble_admit::PinnedTrustRootSet::from_pinned_roots(vec![pinned_root]).expect("pinned set")
    }

    #[test]
    fn seal_mantle_trust_generates_0600_key_seals_v2_envelope_verifies_against_pinned_root_and_denies_self_signed() {
        use std::os::unix::fs::PermissionsExt;

        let workspace = crate::test_support::process_workspace("cli-seal-mantle-trust").expect("isolated workspace");
        let bin_path = workspace.join("molten-bin");
        let bin_bytes = b"\x7fELF\x02\x01\x01\x00mantle-cli-test-binary";
        std::fs::write(&bin_path, bin_bytes).expect("write test binary");
        let ca_dir = workspace.join("noble-fleet-tcb");
        let pins_bytes = write_pins(&ca_dir);
        let key_path = workspace.join("keys/mantle.key");
        let out_path = workspace.join("state/source-gate-trust.v2.preserves");

        // Without --generate-key, a missing key file fails closed.
        let missing_err = super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "britton-mac-pro".to_owned(),
            molten_bin: Some(bin_path.clone()),
            fleet_tcb_ca_dir: ca_dir.clone(),
            signing_key_file: key_path.clone(),
            generate_key: false,
            out: out_path.clone(),
        })
        .expect_err("missing key without --generate-key fails closed");
        assert!(format!("{missing_err:?}").contains("--generate-key"));
        assert!(!out_path.exists());

        // Parse via Clap and run with --generate-key.
        let parsed = <Harness as clap::Parser>::try_parse_from([
            "node",
            "seal-mantle-trust",
            "--host",
            "britton-mac-pro",
            "--molten-bin",
            bin_path.to_str().expect("utf8 bin"),
            "--fleet-tcb-ca-dir",
            ca_dir.to_str().expect("utf8 ca dir"),
            "--signing-key-file",
            key_path.to_str().expect("utf8 key"),
            "--generate-key",
            "--out",
            out_path.to_str().expect("utf8 out"),
        ])
        .expect("clap parses seal-mantle-trust");
        let super::super::super::command::Top::SealMantleTrust(args) = parsed.command else {
            panic!("expected SealMantleTrust subcommand");
        };
        super::seal_mantle_trust(args).expect("seal-mantle-trust succeeds with --generate-key");

        let key_meta = std::fs::metadata(&key_path).expect("generated key metadata");
        assert_eq!(key_meta.permissions().mode() & 0o777, 0o600, "generated key must be 0600");
        let seed_bytes = std::fs::read(&key_path).expect("read generated key");
        assert_eq!(seed_bytes.len(), 32, "generated key must be 32 raw bytes");

        let sealed_bytes = std::fs::read(&out_path).expect("read sealed v2 trust envelope");
        let sealed_env = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
            &sealed_bytes,
            molten::delegation::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
            molten::delegation::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )
        .expect("sealed output must be canonical kamacite-preserves-packed-canonical-v2 vein_envelope");
        assert_eq!(sealed_env.format(), molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2);

        // Verify with fixed deterministic operator key & pinned TCB root.
        let fixed_seed = [0x42_u8; 32];
        let fixed_key_path = workspace.join("keys/fixed.key");
        std::fs::write(&fixed_key_path, fixed_seed).expect("write fixed seed");
        let fixed_signing = fixed_mantle_test_signing_key();
        let pinned_set = fixed_mantle_pinned_root_set();

        let out_fixed = workspace.join("state/source-gate-trust-fixed.v2.preserves");
        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "britton-mac-pro".to_owned(),
            molten_bin: Some(bin_path.clone()),
            fleet_tcb_ca_dir: ca_dir.clone(),
            signing_key_file: fixed_key_path,
            generate_key: false,
            out: out_fixed.clone(),
        })
        .expect("seal with fixed operator key");

        let admitted = super::verify_mantle_trust_file_with_roots(&out_fixed, &pinned_set, false)
            .expect("v2 envelope verifies strictly against PinnedTrustRootSet");
        assert_eq!(admitted.claims.host, "britton-mac-pro");
        assert_eq!(admitted.claims.molten_bin_blake3.as_hex(), blake3::hash(bin_bytes).to_hex().as_str());
        assert_eq!(admitted.claims.fleet_tcb_pins_blake3.as_hex(), blake3::hash(&pins_bytes).to_hex().as_str());
        assert_eq!(admitted.signature_scheme, molten::delegation::noble_admit::SignatureScheme::Ed25519Strict);
        assert!(admitted.non_claims.is_asymmetric_signature_verified);
        assert!(!admitted.non_claims.is_legacy_json_fallback_used);

        // Self-signed envelope (from the randomly generated key) MUST be denied against pinned_set.
        assert!(
            super::verify_mantle_trust_file_with_roots(&out_path, &pinned_set, false).is_err(),
            "self-signed envelope must be denied against pinned trust roots"
        );

        // Legacy JSON MUST be denied for admission and strictly non-admitting under --legacy-audit.
        let legacy_path = workspace.join("state/legacy-source-gate-trust.json");
        let legacy_json = br#"{"schema":"molten-node-source-trust-v2-mantle","host":"britton-mac-pro"}"#;
        std::fs::write(&legacy_path, legacy_json).expect("write legacy json");
        assert!(super::verify_mantle_trust_file_with_roots(&legacy_path, &pinned_set, false).is_err());
        let audit_err = super::verify_mantle_trust_file_with_roots(&legacy_path, &pinned_set, true)
            .expect_err("--legacy-audit must never admit");
        assert!(audit_err.to_string().contains("is_admitted=false"));
        let diag = super::audit_legacy_mantle_trust_readonly(legacy_json);
        assert!(!diag.is_admitted);
        assert!(diag.is_utf8_json_object);

        // Public summary never exposes secret key bytes.
        let validated =
            molten::daemon_core::seal_mantle_trust_paths("britton-mac-pro", &bin_path, &ca_dir, &fixed_signing)
                .expect("validated trust");
        let fixed_env = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical(
            &std::fs::read(&out_fixed).expect("read fixed"),
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )
        .expect("decode fixed");
        let summary = super::format_public_summary(&validated, &fixed_env, &out_fixed, &out_fixed);
        assert!(summary.contains("kamacite-preserves-packed-canonical-v2"));
        assert!(summary.contains(&validated.host));
        assert!(summary.contains(&validated.molten_bin_blake3));
        assert!(summary.contains(&validated.fleet_tcb_pins_blake3));
        assert!(!summary.contains(&hex::encode(fixed_seed)), "summary must never print secret key bytes");

        // Reject unsupported output extension fail-closed.
        let bad_ext = workspace.join("state/source-gate-trust.txt");
        assert!(
            super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
                host: "britton-mac-pro".to_owned(),
                molten_bin: Some(bin_path.clone()),
                fleet_tcb_ca_dir: ca_dir.clone(),
                signing_key_file: workspace.join("keys/fixed.key"),
                generate_key: false,
                out: bad_ext.clone(),
            })
            .is_err()
        );
        assert!(!bad_ext.exists());

        // Daemon-compatible `.json` output writes legacy JSON + `$PREV_GEN` rollback companions
        // alongside sibling `.v2.preserves` envelopes so dual-generation rollback and daemon
        // startup never break.
        let daemon_state = workspace.join("daemon-state");
        let json_out = daemon_state.join(molten::daemon_core::SOURCE_GATE_TRUST_FILE);
        let bin_gen_a = workspace.join("molten-gen-a");
        let bin_gen_b = workspace.join("molten-gen-b");
        let gen_a_bytes = b"\x7fELF\x02\x01\x01\x00mantle-daemon-gen-a";
        let gen_b_bytes = b"\x7fELF\x02\x01\x01\x00mantle-daemon-gen-b";
        std::fs::write(&bin_gen_a, gen_a_bytes).expect("write gen a");
        std::fs::write(&bin_gen_b, gen_b_bytes).expect("write gen b");
        let hash_a = blake3::hash(gen_a_bytes);
        let hash_b = blake3::hash(gen_b_bytes);

        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "aspen1".to_owned(),
            molten_bin: Some(bin_gen_a),
            fleet_tcb_ca_dir: ca_dir.clone(),
            signing_key_file: workspace.join("keys/fixed.key"),
            generate_key: false,
            out: json_out.clone(),
        })
        .expect("seal gen A to source-gate-trust.json");
        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "aspen1".to_owned(),
            molten_bin: Some(bin_gen_b),
            fleet_tcb_ca_dir: ca_dir.clone(),
            signing_key_file: workspace.join("keys/fixed.key"),
            generate_key: false,
            out: json_out.clone(),
        })
        .expect("seal gen B to source-gate-trust.json");

        // Primary `source-gate-trust.json` parses cleanly as daemon `MantleTrust` for Gen B,
        // and BOTH `$PREV_GEN` rollback JSON companions coexist with valid Ed25519 signatures!
        let primary_json: molten::daemon_core::MantleTrust =
            serde_json::from_slice(&std::fs::read(&json_out).expect("read primary json")).expect("parse primary json");
        assert_eq!(primary_json.schema, molten::daemon_core::MANTLE_TRUST_SCHEMA);
        assert_eq!(primary_json.molten_bin_blake3, hash_b.to_hex().as_str());
        for (expected_hash, label) in [(hash_a, "gen-a"), (hash_b, "gen-b")] {
            let companion_json_path =
                daemon_state.join(molten::daemon_core::generation_keyed_trust_filename(expected_hash));
            let companion: molten::daemon_core::MantleTrust =
                serde_json::from_slice(&std::fs::read(&companion_json_path).expect("read companion json"))
                    .expect("parse companion json");
            assert_eq!(companion.schema, molten::daemon_core::MANTLE_TRUST_SCHEMA, "{label}");
            assert_eq!(companion.molten_bin_blake3, expected_hash.to_hex().as_str(), "{label}");
            let msg = molten::daemon_core::canonical_signing_message(
                &companion.host,
                &companion.molten_bin_path,
                &companion.molten_bin_blake3,
                &companion.fleet_tcb_ca_dir,
                &companion.fleet_tcb_pins_blake3,
            );
            let sig_bytes: [u8; 64] =
                hex::decode(&companion.signature_hex).expect("sig hex").try_into().expect("64-byte sig");
            let sig = ed25519_dalek::Signature::from_bytes(&sig_bytes);
            fixed_signing
                .verifying_key()
                .verify_strict(msg.as_bytes(), &sig)
                .expect("companion JSON signature verifies strictly under pinned operator key");

            let companion_v2_path =
                daemon_state.join(format!("source-gate-trust.{}.v2.preserves", &expected_hash.to_hex().as_str()[..16]));
            let admitted_v2 = super::verify_mantle_trust_file_with_roots(&companion_v2_path, &pinned_set, false)
                .expect("companion v2 envelope verifies strictly under pinned root");
            assert_eq!(admitted_v2.claims.molten_bin_blake3.as_hex(), expected_hash.to_hex().as_str(), "{label}");
        }
        let sibling_v2 = daemon_state.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE);
        let admitted_primary_v2 = super::verify_mantle_trust_file_with_roots(&sibling_v2, &pinned_set, false)
            .expect("sibling source-gate-trust.v2.preserves verifies");
        assert_eq!(admitted_primary_v2.claims.molten_bin_blake3.as_hex(), hash_b.to_hex().as_str());

        // Exercise the live daemon admission entrypoint directly against `daemon_state` to prove
        // `source-gate-trust.json` hits `is_mantle_trust_v2` + `parse_and_validate_mantle_trust`
        // (failing only at the `/nix/store` immutable path check on our temp workspace, never at
        // legacy JSON parsing or `source trust selection`).
        let daemon_root = molten::node_state::DirectoryRoot::open_existing(&daemon_state).expect("open daemon state");
        let Err(daemon_err) = molten::daemon_core::verify_selected_node_output_with_root(&daemon_root) else {
            panic!("temp workspace path must fail /nix/store check after mantle JSON parse succeeds");
        };
        let daemon_err_text = format!("{daemon_err:#}");
        assert!(
            ["/nix/store", "molten_bin_path"].iter().any(|needle| daemon_err_text.contains(needle)),
            "daemon admission must recognize sealed source-gate-trust.json as MantleTrust v2; got: {daemon_err_text}"
        );
        assert!(
            !daemon_err_text.contains("source trust selection"),
            "daemon admission must not fail source trust selection on sealed source-gate-trust.json; got: {daemon_err_text}"
        );
        assert!(
            !daemon_err_text.contains("parse failed"),
            "daemon admission must not fail JSON parsing on sealed source-gate-trust.json; got: {daemon_err_text}"
        );

        // Re-sealing with a 64-hex key file produces bit-identical canonical v2 envelope bytes.
        let hex_key_path = workspace.join("keys/mantle.hex");
        std::fs::write(&hex_key_path, format!("{}\n", hex::encode(&seed_bytes))).expect("write hex key");
        let out_path_hex = workspace.join("state/source-gate-trust-hex.v2.preserves");
        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "britton-mac-pro".to_owned(),
            molten_bin: Some(bin_path),
            fleet_tcb_ca_dir: ca_dir,
            signing_key_file: hex_key_path,
            generate_key: false,
            out: out_path_hex.clone(),
        })
        .expect("seal-mantle-trust accepts 64-hex key");
        assert_eq!(std::fs::read(&out_path_hex).expect("read hex-sealed trust"), sealed_bytes);

        // Omitting --molten-bin defaults to canonicalized /proc/self/exe.
        let out_self = workspace.join("state/source-gate-trust-self.v2.preserves");
        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "aspen2".to_owned(),
            molten_bin: None,
            fleet_tcb_ca_dir: workspace.join("noble-fleet-tcb"),
            signing_key_file: workspace.join("keys/fixed.key"),
            generate_key: false,
            out: out_self.clone(),
        })
        .expect("seal-mantle-trust defaults --molten-bin to /proc/self/exe");
        let admitted_self = super::verify_mantle_trust_file_with_roots(&out_self, &pinned_set, false)
            .expect("verify self-exe v2 envelope");
        let expected_self_path = std::fs::canonicalize("/proc/self/exe").expect("canonical /proc/self/exe");
        assert_eq!(admitted_self.claims.molten_bin_path, expected_self_path.to_str().expect("utf8 self exe"));
        assert_eq!(
            admitted_self.claims.molten_bin_blake3.as_hex(),
            blake3::hash(&std::fs::read(&expected_self_path).expect("read self exe")).to_hex().as_str()
        );
    }
}
