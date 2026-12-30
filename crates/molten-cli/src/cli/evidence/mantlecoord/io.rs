//! Fail-closed filesystem validation, state locking, bounded JSON reading, and atomic writes for
//! `molten mantle-coord`.

pub(super) fn validate_no_traversal_or_symlink_path(
    path: &std::path::Path,
    label: &str,
) -> molten::failures::Result<()> {
    if path.as_os_str().is_empty() {
        return Err(invalid(format!("{label} path must not be empty")));
    }
    for component in path.components() {
        if matches!(component, std::path::Component::ParentDir) {
            return Err(invalid(format!("{label} path `{}` must not contain `..` path traversal", path.display())));
        }
    }
    let mut current = std::path::PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(invalid(format!(
                        "{label} path component `{}` must not be a symlink",
                        current.display()
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(molten::failures::Failure::from(error)),
        }
    }
    Ok(())
}

pub(super) fn validate_clean_state_root(state_root: &std::path::Path) -> molten::failures::Result<()> {
    validate_no_traversal_or_symlink_path(state_root, "state_root")?;
    match std::fs::symlink_metadata(state_root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!(
                    "state_root `{}` must be a regular directory, not a symlink or file",
                    state_root.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    Ok(())
}

pub(super) fn validate_state_subdir(
    state_root: &std::path::Path,
    leaf_subdir: &str,
) -> molten::failures::Result<std::path::PathBuf> {
    let coord_dir = state_root.join(super::input::MANTLE_COORD_DIR);
    check_optional_regular_dir(&coord_dir, super::input::MANTLE_COORD_DIR)?;
    let leaf = coord_dir.join(leaf_subdir);
    check_optional_regular_dir(&leaf, leaf_subdir)?;
    Ok(leaf)
}

fn check_optional_regular_dir(dir: &std::path::Path, label: &str) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!(
                    "{label} directory `{}` must be a regular directory, not a symlink or file",
                    dir.display()
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

pub(super) fn check_optional_regular_file(path: &std::path::Path, label: &str) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid(format!(
                    "{label} path `{}` must be a regular file, not a symlink or directory",
                    path.display()
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

pub(super) fn acquire_state_lock(state_root: &std::path::Path) -> molten::failures::Result<std::fs::File> {
    let coord_dir = state_root.join(super::input::MANTLE_COORD_DIR);
    check_optional_regular_dir(&coord_dir, super::input::MANTLE_COORD_DIR)?;
    let lock_path = coord_dir.join(super::input::COORD_LOCK_FILE);
    let owned_fd = rustix::fs::open(
        &lock_path,
        rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .map_err(|error| invalid(format!("open mantle-coord lock {}: {error}", lock_path.display())))?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(invalid(format!("mantle-coord lock `{}` must be a regular file", lock_path.display())));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)
        .map_err(|error| invalid(format!("acquire mantle-coord lock {}: {error}", lock_path.display())))?;
    Ok(file)
}

pub(super) fn list_envelope_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::with_capacity(super::input::MAX_DIR_ENTRIES.min(256));
    let mut visited: usize = 0;
    for entry in std::fs::read_dir(dir).map_err(molten::failures::Failure::from)? {
        visited += 1;
        if visited > super::input::MAX_DIR_ENTRIES || out.len() >= super::input::MAX_DIR_ENTRIES {
            return Err(invalid(format!(
                "directory {} exceeds {} entry bound",
                dir.display(),
                super::input::MAX_DIR_ENTRIES
            )));
        }
        let entry = entry.map_err(molten::failures::Failure::from)?;
        let file_type = entry.file_type().map_err(molten::failures::Failure::from)?;
        if file_type.is_symlink() {
            return Err(invalid(format!("unexpected symlink in {}: {}", dir.display(), entry.path().display())));
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(invalid(format!("non-UTF-8 file name in {}", dir.display())));
        };
        if name.starts_with('.') {
            continue;
        }
        if name.ends_with(".json") {
            return Err(invalid(format!(
                "legacy JSON file `{}` is rejected fail-closed; expected canonical \
                 kamacite-preserves-packed-canonical-v2 `.preserves` vein_envelope",
                entry.path().display()
            )));
        }
        if !name.ends_with(".preserves") {
            continue;
        }
        if !file_type.is_file() {
            return Err(invalid(format!("expected regular file for Preserves envelope {}", entry.path().display())));
        }
        out.push(entry.path());
    }
    Ok(out)
}

pub(super) fn parse_optional_b3_digest(raw: &str, field: &str) -> molten::failures::Result<String> {
    molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_with_policy(
        raw,
        molten_preserves_core::kamacite_v2::DigestPrefixPolicy::OptionalSingleB3,
    )
    .map(|digest| digest.as_hex().to_owned())
    .map_err(|error| invalid(format!("invalid {field} `{raw}`: {error}")))
}

fn open_regular_nofollow_readonly(path: &std::path::Path, label: &str) -> molten::failures::Result<std::fs::File> {
    let owned_fd = rustix::fs::open(
        path,
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK,
        rustix::fs::Mode::empty(),
    )
    .map_err(|error| invalid(format!("open {label} {}: {error}", path.display())))?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(invalid(format!("{label} `{}` must be a regular file", path.display())));
    }
    Ok(file)
}

pub(super) fn read_bounded_bytes(path: &std::path::Path, label: &str) -> molten::failures::Result<Vec<u8>> {
    let file = open_regular_nofollow_readonly(path, label)?;
    let mut bytes = Vec::new();
    let max_bytes = molten_preserves_core::kamacite_v2::MAX_VEIN_ENVELOPE_BYTES;
    std::io::Read::read_to_end(&mut std::io::Read::take(file, max_bytes + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > max_bytes {
        return Err(invalid(format!("{label} {} exceeds {max_bytes} byte bound", path.display())));
    }
    Ok(bytes)
}

pub(super) fn encode_host_gc_fence_envelope(
    state: &super::input::HostGcFenceState,
) -> molten::failures::Result<molten_preserves_core::kamacite_v2::VeinEnvelope> {
    let payload = molten_preserves_core::model::PackedValue::symbol_record("mantle-gc-host-fence-v1", vec![
        molten_preserves_core::model::PackedValue::string(&state.schema),
        molten_preserves_core::model::PackedValue::string(&state.host),
        molten_preserves_core::model::PackedValue::from(state.generation_fence),
        molten_preserves_core::model::PackedValue::string(&state.last_plan_digest_blake3),
        molten_preserves_core::model::PackedValue::string(&state.last_decision_digest_blake3),
        molten_preserves_core::model::PackedValue::from(state.updated_at_ms),
    ]);
    molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        super::input::HOST_GC_FENCE_SCHEMA,
        molten::mantle_coord::MANTLE_COORD_ENVELOPE_DOMAIN,
        payload,
    )
    .map_err(|error| invalid(format!("seal host GC fence v2 envelope: {error}")))
}

pub(super) fn decode_host_gc_fence_envelope(
    bytes: &[u8],
) -> molten::failures::Result<(super::input::HostGcFenceState, molten_preserves_core::kamacite_v2::VeinEnvelope)> {
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        bytes,
        super::input::HOST_GC_FENCE_SCHEMA,
        molten::mantle_coord::MANTLE_COORD_ENVELOPE_DOMAIN,
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )
    .map_err(|error| invalid(format!("decode host GC fence v2 envelope: {error}")))?;
    let fields = envelope
        .payload()
        .symbol_record_fields("mantle-gc-host-fence-v1", 6)
        .ok_or_else(|| invalid("expected mantle-gc-host-fence-v1 record"))?;
    let req_str = |value: &molten_preserves_core::model::PackedValue, label: &str| {
        value.as_str().map(String::from).ok_or_else(|| invalid(format!("expected string for {label}")))
    };
    let req_u64 = |value: &molten_preserves_core::model::PackedValue, label: &str| match value {
        molten_preserves_core::model::PackedValue::SignedInteger(integer) => integer
            .to_i128()
            .and_then(|num| u64::try_from(num).ok())
            .ok_or_else(|| invalid(format!("expected u64 for {label}"))),
        _ => Err(invalid(format!("expected u64 for {label}"))),
    };
    let state = super::input::HostGcFenceState {
        schema: req_str(&fields[0], "schema")?,
        host: req_str(&fields[1], "host")?,
        generation_fence: req_u64(&fields[2], "generation_fence")?,
        last_plan_digest_blake3: req_str(&fields[3], "last_plan_digest_blake3")?,
        last_decision_digest_blake3: req_str(&fields[4], "last_decision_digest_blake3")?,
        updated_at_ms: req_u64(&fields[5], "updated_at_ms")?,
    };
    Ok((state, envelope))
}

pub(super) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> molten::failures::Result<()> {
    let Some(name) = path.file_name() else {
        return Err(invalid(format!("output path {} has no file name", path.display())));
    };
    validate_no_traversal_or_symlink_path(path, "output")?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
        validate_no_traversal_or_symlink_path(parent, "output parent")?;
    }
    let nonce = molten::daemon_core::random_staging_nonce()?;
    let mut staging_name = std::ffi::OsString::from(".");
    staging_name.push(name);
    staging_name.push(format!(".staging.{}", hex::encode(nonce)));
    let staging = path.with_file_name(staging_name);

    let write_result = (|| -> molten::failures::Result<()> {
        let owned_fd = rustix::fs::open(
            &staging,
            rustix::fs::OFlags::WRONLY
                | rustix::fs::OFlags::CREATE
                | rustix::fs::OFlags::EXCL
                | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        )
        .map_err(|error| invalid(format!("create staging file {}: {error}", staging.display())))?;
        let mut file = std::fs::File::from(owned_fd);
        std::io::Write::write_all(&mut file, bytes).map_err(molten::failures::Failure::from)?;
        file.sync_all().map_err(molten::failures::Failure::from)?;
        drop(file);
        std::fs::rename(&staging, path).map_err(molten::failures::Failure::from)
    })();
    if let Err(err) = write_result {
        if let Err(cleanup_err) = std::fs::remove_file(&staging)
            && cleanup_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(invalid(format!(
                "{err}; additionally failed to clean up staging file {}: {cleanup_err}",
                staging.display()
            )));
        }
        return Err(err);
    }
    Ok(())
}

pub(super) fn invalid(message: impl Into<String>) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}
