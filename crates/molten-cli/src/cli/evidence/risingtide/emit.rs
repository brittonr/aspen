//! Signed provenance receipt emission and Ed25519 signing-key management.
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt signing interop pending ML-DSA-87 receipt
// v2 migration

pub(super) fn run_emit(args: super::input::EmitArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    let receipts_path = super::io::validate_rising_tide_subdir(&args.state_root, super::input::RECEIPTS_SUBDIR)?;
    let key_path = args.signing_key.unwrap_or_else(|| args.state_root.join(super::input::DEFAULT_SIGNING_KEY_FILE));
    let signing_key = load_or_create_signing_key(&key_path)?;
    let recorded_at_unix_secs = match args.recorded_at_unix {
        Some(ts) => ts,
        None => crate::app::shared::safefs::current_unix_secs()?,
    };

    let mut receipt = molten::rising_tide::RisingTideReceipt {
        schema: String::from(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: args.repo,
        git_rev: args.git_rev,
        host: args.host,
        arch: args.arch,
        generation_blake3: args.generation_blake3,
        provenance_class: args.provenance,
        status: args.status,
        profile: args.profile,
        replay_digest_blake3: args.replay_digest,
        guest_image_closure_digest: args.guest_closure,
        non_claims: args.non_claims,
        recorded_at_unix_secs,
        fabric_logical_tick: args.logical_tick,
        ttl_secs: args.ttl_secs,
        signer_key_id: String::new(),
        signature_hex: String::new(),
    };
    receipt
        .sign_with_key(&signing_key)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("failed to sign rising-tide receipt: {error}")))?;
    receipt.verify_signature_with_key(&signing_key.verifying_key()).map_err(|error| {
        crate::app::shared::safefs::invalid(format!("self-verification of rising-tide receipt failed: {error}"))
    })?;

    let receipt_blake3 = receipt.receipt_blake3();
    let envelope = molten::rising_tide::encode_rising_tide_receipt_envelope(&receipt).map_err(|error| {
        crate::app::shared::safefs::invalid(format!("seal rising-tide receipt v2 vein_envelope: {error}"))
    })?;
    let envelope_digest_blake3 = envelope.envelope_digest().as_hex().to_owned();
    let receipt_path = receipts_path.join(format!("{receipt_blake3}.preserves"));
    crate::app::shared::safefs::write_atomic(&receipt_path, envelope.canonical_bytes())?;
    debug_assert!(!receipt_blake3.is_empty(), "rising-tide receipt blake3 must be non-empty");
    debug_assert!(receipt_path.exists(), "rising-tide receipt file must exist after atomic write");

    let output = super::input::EmitOutput {
        receipt_blake3,
        envelope_encoding: molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2,
        envelope_digest_blake3,
        path: receipt_path.display().to_string(),
        receipt,
    };
    let rendered = if args.json {
        serde_json::to_string_pretty(&output)
    } else {
        serde_json::to_string(&output)
    }
    .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize emit output: {error}")))?;
    println!("{rendered}");
    Ok(())
}

fn read_existing_signing_key(path: &std::path::Path) -> molten::failures::Result<ed25519_dalek::SigningKey> {
    let file = crate::app::shared::safefs::open_regular_nofollow_readonly(path, "signing_key")?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, super::input::MAX_SIGNING_KEY_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > super::input::MAX_SIGNING_KEY_BYTES {
        return Err(crate::app::shared::safefs::invalid("signing key file exceeds maximum expected size"));
    }
    let seed = molten::daemon_core::parse_ed25519_seed(&bytes)?;
    Ok(ed25519_dalek::SigningKey::from_bytes(&seed))
}

fn load_or_create_signing_key(path: &std::path::Path) -> molten::failures::Result<ed25519_dalek::SigningKey> {
    crate::app::shared::safefs::validate_no_traversal_or_symlink_path(path, "signing_key")?;
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "signing key `{}` must be a regular file, not a symlink",
                    path.display()
                )));
            }
            debug_assert!(meta.is_file(), "existing signing key must be a regular file");
            return read_existing_signing_key(path);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
        crate::app::shared::safefs::validate_no_traversal_or_symlink_path(parent, "signing_key parent")?;
    }

    let seed = molten::daemon_core::generate_ed25519_seed()?;
    match rustix::fs::open(
        path,
        rustix::fs::OFlags::WRONLY
            | rustix::fs::OFlags::CREATE
            | rustix::fs::OFlags::EXCL
            | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    ) {
        Ok(owned_fd) => {
            let mut file = std::fs::File::from(owned_fd);
            std::io::Write::write_all(&mut file, &seed).map_err(molten::failures::Failure::from)?;
            file.sync_all().map_err(molten::failures::Failure::from)?;
            debug_assert_eq!(seed.len(), 32, "generated Ed25519 seed must be 32 bytes");
            Ok(ed25519_dalek::SigningKey::from_bytes(&seed))
        }
        Err(rustix::io::Errno::EXIST) => read_existing_signing_key(path),
        Err(error) => {
            Err(crate::app::shared::safefs::invalid(format!("create signing key {}: {error}", path.display())))
        }
    }
}
