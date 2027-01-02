//! Fail-closed filesystem validation, state locking, bounded JSON reading, and atomic writes for
//! `molten mantle-coord`.

pub(super) fn validate_state_subdir(
    state_root: &std::path::Path,
    leaf_subdir: &str,
) -> molten::failures::Result<std::path::PathBuf> {
    let coord_dir = state_root.join(super::input::MANTLE_COORD_DIR);
    crate::app::shared::safefs::check_optional_regular_dir(&coord_dir, super::input::MANTLE_COORD_DIR)?;
    let leaf = coord_dir.join(leaf_subdir);
    crate::app::shared::safefs::check_optional_regular_dir(&leaf, leaf_subdir)?;
    Ok(leaf)
}

pub(super) fn check_optional_regular_file(path: &std::path::Path, label: &str) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(crate::app::shared::safefs::invalid(format!(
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
    crate::app::shared::safefs::check_optional_regular_dir(&coord_dir, super::input::MANTLE_COORD_DIR)?;
    let lock_path = coord_dir.join(super::input::COORD_LOCK_FILE);
    let owned_fd = rustix::fs::open(
        &lock_path,
        rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .map_err(|error| {
        crate::app::shared::safefs::invalid(format!("open mantle-coord lock {}: {error}", lock_path.display()))
    })?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(crate::app::shared::safefs::invalid(format!(
            "mantle-coord lock `{}` must be a regular file",
            lock_path.display()
        )));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive).map_err(|error| {
        crate::app::shared::safefs::invalid(format!("acquire mantle-coord lock {}: {error}", lock_path.display()))
    })?;
    debug_assert!(meta.is_file(), "acquired lock target must be a regular file");
    debug_assert!(lock_path.exists(), "lock file must exist on disk while held");
    Ok(file)
}

pub(super) fn list_envelope_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    crate::app::shared::safefs::list_envelope_files(dir, super::input::MAX_DIR_ENTRIES, "legacy JSON file")
}

pub(super) struct DigestField<'a>(pub(super) &'a str);

pub(super) fn parse_optional_b3_digest(raw: &str, field: DigestField<'_>) -> molten::failures::Result<String> {
    let field = field.0;
    molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_with_policy(
        raw,
        molten_preserves_core::kamacite_v2::DigestPrefixPolicy::OptionalSingleB3,
    )
    .map(|digest| digest.as_hex().to_owned())
    .map_err(|error| crate::app::shared::safefs::invalid(format!("invalid {field} `{raw}`: {error}")))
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
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: super::input::HOST_GC_FENCE_SCHEMA,
            domain_tag: molten::mantle_coord::MANTLE_COORD_ENVELOPE_DOMAIN,
        },
        payload,
    )
    .map_err(|error| crate::app::shared::safefs::invalid(format!("seal host GC fence v2 envelope: {error}")))
}

pub(super) fn decode_host_gc_fence_envelope(
    bytes: &[u8],
) -> molten::failures::Result<(super::input::HostGcFenceState, molten_preserves_core::kamacite_v2::VeinEnvelope)> {
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        bytes,
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: super::input::HOST_GC_FENCE_SCHEMA,
            domain_tag: molten::mantle_coord::MANTLE_COORD_ENVELOPE_DOMAIN,
        },
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )
    .map_err(|error| crate::app::shared::safefs::invalid(format!("decode host GC fence v2 envelope: {error}")))?;
    let fields = envelope
        .payload()
        .symbol_record_fields("mantle-gc-host-fence-v1", 6)
        .ok_or_else(|| crate::app::shared::safefs::invalid("expected mantle-gc-host-fence-v1 record"))?;
    let req_str = |value: &molten_preserves_core::model::PackedValue, label: &str| {
        value
            .as_str()
            .map(String::from)
            .ok_or_else(|| crate::app::shared::safefs::invalid(format!("expected string for {label}")))
    };
    let req_u64 = |value: &molten_preserves_core::model::PackedValue, label: &str| match value {
        molten_preserves_core::model::PackedValue::SignedInteger(integer) => integer
            .to_i128()
            .and_then(|num| u64::try_from(num).ok())
            .ok_or_else(|| crate::app::shared::safefs::invalid(format!("expected u64 for {label}"))),
        molten_preserves_core::model::PackedValue::Boolean(_)
        | molten_preserves_core::model::PackedValue::Double(_)
        | molten_preserves_core::model::PackedValue::String(_)
        | molten_preserves_core::model::PackedValue::ByteString(_)
        | molten_preserves_core::model::PackedValue::Symbol(_)
        | molten_preserves_core::model::PackedValue::Record(_)
        | molten_preserves_core::model::PackedValue::Sequence(_)
        | molten_preserves_core::model::PackedValue::Set(_)
        | molten_preserves_core::model::PackedValue::Dictionary(_)
        | molten_preserves_core::model::PackedValue::Embedded(_) => {
            Err(crate::app::shared::safefs::invalid(format!("expected u64 for {label}")))
        }
    };
    let state = super::input::HostGcFenceState {
        schema: req_str(&fields[0], "schema")?,
        host: req_str(&fields[1], "host")?,
        generation_fence: req_u64(&fields[2], "generation_fence")?,
        last_plan_digest_blake3: req_str(&fields[3], "last_plan_digest_blake3")?,
        last_decision_digest_blake3: req_str(&fields[4], "last_decision_digest_blake3")?,
        updated_at_ms: req_u64(&fields[5], "updated_at_ms")?,
    };
    debug_assert_eq!(fields.len(), 6, "host GC fence record must have 6 fields");
    debug_assert!(!envelope.canonical_bytes().is_empty(), "decoded host GC fence envelope must be non-empty");
    Ok((state, envelope))
}
