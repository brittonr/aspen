//! `molten node seal-mantle-trust`: sign a zero-Nix `molten-node-source-trust-v2-mantle` trust
//! file.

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
    let trust = molten::daemon_core::seal_mantle_trust_paths(&host, &molten_bin_path, &fleet_tcb_ca_dir, &signing_key)?;
    let mut rendered = serde_json::to_string_pretty(&trust)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("serialize mantle trust: {error}")))?;
    rendered.push('\n');

    write_atomic(&out, rendered.as_bytes())?;
    println!("{}", format_public_summary(&trust, &out));
    Ok(())
}

fn format_public_summary(trust: &molten::daemon_core::MantleTrust, out: &std::path::Path) -> String {
    format!(
        "node seal-mantle-trust host={} molten_bin_blake3={} fleet_tcb_pins_blake3={} ed25519_public_key={} out={}",
        trust.host,
        trust.molten_bin_blake3,
        trust.fleet_tcb_pins_blake3,
        trust.ed25519_public_key,
        out.display()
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
    if write_result.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    write_result
}

#[cfg(test)]
mod tests {
    #[derive(clap::Parser)]
    struct Harness {
        #[command(subcommand)]
        command: super::super::super::command::Top,
    }

    fn sample_npkg_v3_bytes(tag: &[u8]) -> Vec<u8> {
        let entry_count: u32 = 2;
        let dir_end =
            molten::daemon_core::NPTB_HEADER_SIZE + (entry_count as usize) * molten::daemon_core::NPTB_ENTRY_SIZE;
        let mut proof_table = vec![0u8; dir_end];
        proof_table[0..8].copy_from_slice(molten::daemon_core::NPTB_V1_MAGIC);
        proof_table[8..12].copy_from_slice(&entry_count.to_le_bytes());

        for idx in 0..entry_count {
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

            let rec_off = molten::daemon_core::NPTB_HEADER_SIZE + (idx as usize) * molten::daemon_core::NPTB_ENTRY_SIZE;
            let rec = &mut proof_table[rec_off..rec_off + molten::daemon_core::NPTB_ENTRY_SIZE];
            rec[128..160].copy_from_slice(nld1_b3.as_bytes());
            rec[160..168].copy_from_slice(&nld1_off.to_le_bytes());
            rec[168..176].copy_from_slice(&(nld1.len() as u64).to_le_bytes());
            rec[184..188].copy_from_slice(&molten::daemon_core::NPKG_V3_VERIFICATION_DEPTH.to_le_bytes());
            rec[188..192].copy_from_slice(&0u32.to_le_bytes());
        }

        let mut bytes = vec![0u8; molten::daemon_core::NPKG_V3_HEADER_SIZE];
        bytes.extend_from_slice(tag);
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

        let total_file_len = bytes.len() as u64;
        bytes[0..8].copy_from_slice(molten::daemon_core::NPKG_V3_MAGIC);
        bytes[8..12].copy_from_slice(&molten::daemon_core::NPKG_VERSION_V3.to_le_bytes());
        bytes[12..16].copy_from_slice(&molten::daemon_core::NPKG_FLAG_HAS_PROOF_TABLE.to_le_bytes());
        bytes[240..248].copy_from_slice(&total_file_len.to_le_bytes());
        bytes[248..256].copy_from_slice(&0u64.to_le_bytes());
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

    #[test]
    fn seal_mantle_trust_generates_0600_key_signs_and_never_exposes_secret() {
        use std::os::unix::fs::PermissionsExt;

        let workspace = crate::test_support::process_workspace("cli-seal-mantle-trust").expect("isolated workspace");
        let bin_path = workspace.join("molten-bin");
        let bin_bytes = b"\x7fELF\x02\x01\x01\x00mantle-cli-test-binary";
        std::fs::write(&bin_path, bin_bytes).expect("write test binary");
        let ca_dir = workspace.join("noble-fleet-tcb");
        let pins_bytes = write_pins(&ca_dir);
        let key_path = workspace.join("keys/mantle.key");
        let out_path = workspace.join("state/source-gate-trust.json");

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

        let sealed_bytes = std::fs::read(&out_path).expect("read sealed trust file");
        let sealed: molten::daemon_core::MantleTrust =
            serde_json::from_slice(&sealed_bytes).expect("parse sealed trust");
        assert_eq!(sealed.schema, molten::daemon_core::MANTLE_TRUST_SCHEMA);
        assert_eq!(sealed.host, "britton-mac-pro");
        assert_eq!(sealed.molten_bin_blake3, blake3::hash(bin_bytes).to_hex().as_str());
        assert_eq!(sealed.fleet_tcb_pins_blake3, blake3::hash(&pins_bytes).to_hex().as_str());

        let summary = super::format_public_summary(&sealed, &out_path);
        assert!(summary.contains(&sealed.host));
        assert!(summary.contains(&sealed.molten_bin_blake3));
        assert!(summary.contains(&sealed.fleet_tcb_pins_blake3));
        assert!(summary.contains(&sealed.ed25519_public_key));
        assert!(summary.contains(&out_path.display().to_string()));
        assert!(!summary.contains(&hex::encode(&seed_bytes)), "summary must never print secret key bytes");

        // Re-sealing with a 64-hex key file produces the exact same public key and signature.
        let hex_key_path = workspace.join("keys/mantle.hex");
        std::fs::write(&hex_key_path, format!("{}\n", hex::encode(&seed_bytes))).expect("write hex key");
        let out_path_hex = workspace.join("state/source-gate-trust-hex.json");
        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "britton-mac-pro".to_owned(),
            molten_bin: Some(bin_path),
            fleet_tcb_ca_dir: ca_dir,
            signing_key_file: hex_key_path,
            generate_key: false,
            out: out_path_hex.clone(),
        })
        .expect("seal-mantle-trust accepts 64-hex key");
        let sealed_hex: molten::daemon_core::MantleTrust =
            serde_json::from_slice(&std::fs::read(&out_path_hex).expect("read hex-sealed trust"))
                .expect("parse hex-sealed trust");
        assert_eq!(sealed_hex, sealed);

        // Omitting --molten-bin defaults to canonicalized /proc/self/exe.
        let out_self = workspace.join("state/source-gate-trust-self.json");
        super::seal_mantle_trust(super::super::super::command::base::SealMantleTrust {
            host: "aspen2".to_owned(),
            molten_bin: None,
            fleet_tcb_ca_dir: workspace.join("noble-fleet-tcb"),
            signing_key_file: key_path,
            generate_key: false,
            out: out_self.clone(),
        })
        .expect("seal-mantle-trust defaults --molten-bin to /proc/self/exe");
        let sealed_self: molten::daemon_core::MantleTrust =
            serde_json::from_slice(&std::fs::read(&out_self).expect("read self-sealed trust"))
                .expect("parse self-sealed trust");
        let expected_self_path = std::fs::canonicalize("/proc/self/exe").expect("canonical /proc/self/exe");
        assert_eq!(sealed_self.molten_bin_path, expected_self_path.to_str().expect("utf8 self exe"));
        assert_eq!(
            sealed_self.molten_bin_blake3,
            blake3::hash(&std::fs::read(&expected_self_path).expect("read self exe")).to_hex().as_str()
        );
    }
}
