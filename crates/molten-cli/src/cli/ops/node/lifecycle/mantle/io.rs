// pqc-interop-quarantine: Mantle trust v1 Ed25519 signing-key I/O interop pending ML-DSA-87
// trust-root v2 migration

const SIGNING_KEY_MAX_BYTES: u64 = 256;
const OWNER_ONLY_KEY_MODE: u32 = 0o600;

pub(super) fn persist_sealed_outputs(
    out: &std::path::Path,
    validated: &molten::daemon_core::MantleTrust,
    wire: &[u8],
) -> molten::failures::Result<std::path::PathBuf> {
    let out_name = out
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("seal-mantle-trust --out must have a UTF-8 leaf"))?;
    let prefix16 = &validated.molten_bin_blake3[..16];

    if out_name.ends_with(".json") {
        let mut rendered_json = serde_json::to_string_pretty(validated)
            .map_err(|error| molten::failures::Failure::invalid_harness(format!("serialize mantle trust: {error}")))?;
        rendered_json.push('\n');
        write_atomic(out, rendered_json.as_bytes())?;

        if out_name == molten::daemon_core::SOURCE_GATE_TRUST_FILE
            && let Ok(bin_bytes) = hex::decode(&validated.molten_bin_blake3)
            && let Ok(arr) = <[u8; 32]>::try_from(bin_bytes)
        {
            let legacy_companion_name =
                molten::daemon_core::generation_keyed_trust_filename(blake3::Hash::from_bytes(arr));
            write_atomic(&out.with_file_name(legacy_companion_name), rendered_json.as_bytes())?;
        }

        let v2_sibling_name = if out_name == molten::daemon_core::SOURCE_GATE_TRUST_FILE {
            String::from(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE)
        } else {
            format!("{}.v2.preserves", out_name.trim_end_matches(".json"))
        };
        let v2_sibling_path = out.with_file_name(v2_sibling_name);
        write_atomic(&v2_sibling_path, wire)?;
        if out_name == molten::daemon_core::SOURCE_GATE_TRUST_FILE {
            write_atomic(&out.with_file_name(format!("source-gate-trust.{prefix16}.v2.preserves")), wire)?;
        }
        debug_assert!(v2_sibling_path.exists());
        Ok(v2_sibling_path)
    } else if out_name.ends_with(".preserves") {
        write_atomic(out, wire)?;
        if out_name == molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE {
            write_atomic(&out.with_file_name(format!("source-gate-trust.{prefix16}.v2.preserves")), wire)?;
        }
        debug_assert!(out.exists());
        Ok(out.to_path_buf())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "seal-mantle-trust --out `{}` must end with `.json` (daemon-compatible + sibling `.v2.preserves`) or \
             `.preserves` (canonical v2 envelope only)",
            out.display()
        )))
    }
}

pub(super) fn read_bounded_trust_file(path: &std::path::Path) -> molten::failures::Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(file, molten_preserves_core::kamacite_v2::MAX_VEIN_ENVELOPE_BYTES + 1),
        &mut bytes,
    )
    .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > molten_preserves_core::kamacite_v2::MAX_VEIN_ENVELOPE_BYTES {
        return Err(molten::failures::Failure::invalid_harness(
            "source-gate-trust file exceeds maximum canonical vein_envelope byte bound",
        ));
    }
    Ok(bytes)
}

pub(super) fn load_or_generate_signing_key(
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
    debug_assert_eq!(seed.len(), 32);
    debug_assert!(path.exists());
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
    debug_assert!(path.exists());
    debug_assert!(!staging.exists());
    Ok(())
}
