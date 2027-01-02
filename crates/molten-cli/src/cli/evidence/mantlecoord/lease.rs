//! Mantle GC lease pinning and lease-directory loading.

pub(super) fn run_lease_pin(args: super::input::LeasePinArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.lease_id, molten_preserves_core::view::FieldLabel("lease_id"))
        .map_err(|error| crate::app::shared::safefs::invalid(format!("{error}")))?;
    molten::mantle_coord::validate_safe_stem(&args.host, molten_preserves_core::view::FieldLabel("host"))
        .map_err(|error| crate::app::shared::safefs::invalid(format!("{error}")))?;
    if args.ttl_ms == 0 {
        return Err(crate::app::shared::safefs::invalid("ttl_ms must be greater than zero"));
    }
    let expires_at_ms = args
        .now_ms
        .checked_add(args.ttl_ms)
        .ok_or_else(|| crate::app::shared::safefs::invalid("now_ms + ttl_ms overflow"))?;

    let lease = molten::mantle_coord::MantleGcLease {
        schema: String::from(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA),
        lease_id: args.lease_id,
        host: args.host,
        pinned_store_paths: args.paths,
        created_at_ms: args.now_ms,
        expires_at_ms,
    };
    let envelope = molten::mantle_coord::encode_gc_lease_envelope(&lease)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("invalid GC lease: {error}")))?;

    let leases_dir = super::io::validate_state_subdir(&args.state_root, super::input::LEASES_SUBDIR)?;
    std::fs::create_dir_all(&leases_dir).map_err(molten::failures::Failure::from)?;
    super::io::validate_state_subdir(&args.state_root, super::input::LEASES_SUBDIR)?;
    let _lock = super::io::acquire_state_lock(&args.state_root)?;

    let lease_path = leases_dir.join(format!("{}.preserves", lease.lease_id));
    super::io::check_optional_regular_file(&lease_path, "lease")?;
    crate::app::shared::safefs::write_atomic(&lease_path, envelope.canonical_bytes())?;
    debug_assert!(lease.expires_at_ms > lease.created_at_ms, "lease expiry must strictly follow creation time");
    debug_assert!(lease_path.exists(), "lease file must exist after atomic write");

    if args.json {
        let output = super::input::LeasePinOutput {
            envelope_encoding: molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2,
            envelope_digest_blake3: envelope.envelope_digest().as_hex().to_owned(),
            path: lease_path.display().to_string(),
            lease,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize lease-pin output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "mantle-coord lease-pin lease_id={} host={} paths={} expires_at_ms={} digest={} path={}",
            lease.lease_id,
            lease.host,
            lease.pinned_store_paths.len(),
            lease.expires_at_ms,
            envelope.envelope_digest().as_hex(),
            lease_path.display()
        );
    }
    Ok(())
}

pub(super) fn load_lease_envelopes(
    dir: &std::path::Path,
) -> molten::failures::Result<Vec<(molten::mantle_coord::MantleGcLease, Vec<u8>)>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "leases directory `{}` must be a regular directory",
                    dir.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = super::io::list_envelope_files(dir)?;
    paths.sort();
    let mut leases = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| {
            crate::app::shared::safefs::invalid(format!("non-UTF-8 lease filename: {}", path.display()))
        })?;
        let raw_bytes = crate::app::shared::safefs::read_bounded_bytes(&path, "GC lease envelope")?;
        let (lease, _envelope) = molten::mantle_coord::decode_gc_lease_envelope(&raw_bytes).map_err(|error| {
            crate::app::shared::safefs::invalid(format!("invalid lease envelope `{stem}.preserves`: {error}"))
        })?;
        if lease.lease_id != stem {
            return Err(crate::app::shared::safefs::invalid(format!(
                "lease file `{stem}.preserves` lease_id `{}` does not match filename stem",
                lease.lease_id
            )));
        }
        if !seen_ids.insert(lease.lease_id.clone()) {
            return Err(crate::app::shared::safefs::invalid(format!(
                "duplicate lease_id `{}` in leases directory",
                lease.lease_id
            )));
        }
        leases.push((lease, raw_bytes));
    }
    debug_assert_eq!(leases.len(), seen_ids.len(), "loaded leases must have unique lease_ids");
    debug_assert!(leases.iter().all(|(_, raw)| !raw.is_empty()), "loaded lease envelopes must be non-empty");
    Ok(leases)
}
