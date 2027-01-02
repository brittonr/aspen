//! Binary field readers, strict path/hex/key validators, and `O_NOFOLLOW` filesystem helpers.

// pqc-interop-quarantine: molten-node-source-trust-v2-mantle Ed25519 verifying key parser interop

pub(super) fn read_u16_le(bytes: &[u8], offset_bytes: usize, field: &str) -> crate::failures::Result<u16> {
    let end = offset_bytes
        .checked_add(2)
        .ok_or_else(|| super::super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset_bytes..end).ok_or_else(|| super::super::invalid(format!("{field} truncated")))?;
    let arr: [u8; 2] = slice.try_into().map_err(|_| super::super::invalid(format!("{field} length mismatch")))?;
    Ok(u16::from_le_bytes(arr))
}

pub(super) fn read_u32_le(bytes: &[u8], offset_bytes: usize, field: &str) -> crate::failures::Result<u32> {
    let end = offset_bytes
        .checked_add(4)
        .ok_or_else(|| super::super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset_bytes..end).ok_or_else(|| super::super::invalid(format!("{field} truncated")))?;
    let arr: [u8; 4] = slice.try_into().map_err(|_| super::super::invalid(format!("{field} length mismatch")))?;
    Ok(u32::from_le_bytes(arr))
}

pub(super) fn read_u64_le(bytes: &[u8], offset_bytes: usize, field: &str) -> crate::failures::Result<u64> {
    let end = offset_bytes
        .checked_add(8)
        .ok_or_else(|| super::super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset_bytes..end).ok_or_else(|| super::super::invalid(format!("{field} truncated")))?;
    let arr: [u8; 8] = slice.try_into().map_err(|_| super::super::invalid(format!("{field} length mismatch")))?;
    Ok(u64::from_le_bytes(arr))
}

pub(super) fn read_bytes32(bytes: &[u8], offset_bytes: usize, field: &str) -> crate::failures::Result<[u8; 32]> {
    let end = offset_bytes
        .checked_add(32)
        .ok_or_else(|| super::super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset_bytes..end).ok_or_else(|| super::super::invalid(format!("{field} truncated")))?;
    slice.try_into().map_err(|_| super::super::invalid(format!("{field} length mismatch")))
}

pub(super) fn validate_bundle_filename(filename: &str) -> crate::failures::Result<()> {
    let is_bounded = !filename.is_empty()
        && filename.len() <= super::types::MAX_BUNDLE_FILENAME_BYTES
        && filename.trim() == filename;
    let has_forbidden_chars = filename.contains('\0') || filename.contains('/') || filename.contains('\\');
    let has_traversal = filename.contains("..") || filename.starts_with('.');
    let has_npkg_stem = filename.ends_with(".npkg") && filename.len() > ".npkg".len();
    if !is_bounded || has_forbidden_chars {
        return Err(super::super::invalid(format!(
            "fleet-tcb-pins.json bundle filename '{filename}' must be a traversal-free .npkg leaf name"
        )));
    }
    if has_traversal || !has_npkg_stem {
        return Err(super::super::invalid(format!(
            "fleet-tcb-pins.json bundle filename '{filename}' must be a traversal-free .npkg leaf name"
        )));
    }
    Ok(())
}

pub(super) fn validate_non_dev_lms_pubkey_blake3(
    value: &str,
    field: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<()> {
    let field_name = field.as_str();
    if value.to_ascii_lowercase().contains("dev") {
        return Err(super::super::invalid(format!("mantle source trust {field_name} rejects dev LMS public key")));
    }
    if value.eq_ignore_ascii_case(super::types::DEV_CI_LMS_PUBKEY_BLAKE3_HEX) {
        return Err(super::super::invalid(format!(
            "mantle source trust {field_name} rejects known CI dev LMS public key digest"
        )));
    }
    let decoded = decode_lower_hex::<32>(value, field)?;
    let empty_hash = *blake3::hash(b"").as_bytes();
    let dev_hash = *blake3::hash(b"dev").as_bytes();
    let is_trivial = decoded == [0u8; 32] || decoded == [0xffu8; 32];
    let is_placeholder = decoded == empty_hash || decoded == dev_hash;
    if is_trivial || is_placeholder {
        return Err(super::super::invalid(format!(
            "mantle source trust {field_name} must be a non-dev, non-placeholder LMS public key BLAKE3 digest"
        )));
    }
    debug_assert!(!is_trivial && !is_placeholder);
    debug_assert_eq!(decoded.len(), 32);
    Ok(())
}

pub(super) fn decode_ed25519_verifying_key(
    value: &str,
    field: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<ed25519_dalek::VerifyingKey> {
    let bytes = decode_lower_hex::<32>(value, field)?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes)
        .map_err(|_| super::super::invalid(format!("mantle source trust has invalid {}", field.as_str())))
}

pub(super) fn validate_host(host: &str) -> crate::failures::Result<()> {
    let is_bounded = !host.is_empty() && host.len() <= super::types::MAX_HOST_BYTES;
    let is_clean = !host.contains('\0') && host.trim() == host;
    if !is_bounded || !is_clean {
        return Err(super::super::invalid(
            "mantle source trust host must be a non-empty bounded string without NUL bytes",
        ));
    }
    Ok(())
}

pub(super) fn validate_clean_absolute_file_path(path: &std::path::Path, field: &str) -> crate::failures::Result<()> {
    let raw = path
        .to_str()
        .ok_or_else(|| super::super::invalid(format!("mantle source trust {field} must be valid UTF-8")))?;
    if !path.is_absolute() {
        return Err(super::super::invalid(format!("mantle source trust {field} must be an absolute path")));
    }
    for component in path.components() {
        match component {
            std::path::Component::ParentDir | std::path::Component::CurDir => {
                return Err(super::super::invalid(format!(
                    "mantle source trust {field} must not contain path traversal"
                )));
            }
            std::path::Component::RootDir | std::path::Component::Normal(_) | std::path::Component::Prefix(_) => {}
        }
    }
    validate_absolute_clean_path(raw, crate::codec::FieldLabel(field))
}

pub(super) fn validate_absolute_clean_path(
    raw: &str,
    field: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<()> {
    let field_name = field.as_str();
    let is_rooted = !raw.is_empty() && raw.starts_with('/');
    let is_clean = !raw.contains('\0') && !raw.ends_with('/');
    if !is_rooted || !is_clean {
        return Err(super::super::invalid(format!(
            "mantle source trust {field_name} must be a canonical absolute path"
        )));
    }
    for segment in raw.split('/').skip(1) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(super::super::invalid(format!(
                "mantle source trust {field_name} must not contain path traversal"
            )));
        }
    }
    Ok(())
}

pub(super) fn validate_store_path(raw: &str, field: crate::codec::FieldLabel<'_>) -> crate::failures::Result<()> {
    validate_absolute_clean_path(raw, field)?;
    molten_core::store_path::validate_canonical_store_subpath(raw).map_err(|reason| {
        super::super::invalid(format!("mantle source trust {} invalid immutable store path: {reason}", field.as_str()))
    })?;
    Ok(())
}

pub(super) fn decode_lower_hex<const N: usize>(
    value: &str,
    field: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<[u8; N]> {
    let field_name = field.as_str();
    if value.len() != N.saturating_mul(2) || !value.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(super::super::invalid(format!(
            "mantle source trust {field_name} must be {} lowercase hex characters",
            N.saturating_mul(2)
        )));
    }
    let mut out = [0u8; N];
    hex::decode_to_slice(value, &mut out).map_err(|error| {
        super::super::invalid(format!("mantle source trust {field_name} hex decode failed: {error}"))
    })?;
    Ok(out)
}

pub(super) fn open_regular_directory(path: &std::path::Path, field: &str) -> crate::failures::Result<cap_std::fs::Dir> {
    if !path.is_absolute() {
        return Err(super::super::invalid(format!("mantle source trust {field} must be an absolute path")));
    }
    let raw = path
        .to_str()
        .ok_or_else(|| super::super::invalid(format!("mantle source trust {field} must be valid UTF-8")))?;
    if raw.contains('\0') {
        return Err(super::super::invalid(format!("mantle source trust {field} must not contain NUL bytes")));
    }
    let open_flags = rustix::fs::OFlags::RDONLY
        | rustix::fs::OFlags::DIRECTORY
        | rustix::fs::OFlags::NOFOLLOW
        | rustix::fs::OFlags::CLOEXEC;
    let mut current_fd = rustix::fs::openat(
        rustix::fs::CWD,
        "/",
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )
    .map_err(|error| {
        super::super::invalid(format!("mantle source trust {field} failed to open root directory: {error}"))
    })?;
    for component in path.components() {
        match component {
            std::path::Component::RootDir => {}
            std::path::Component::Normal(segment) => {
                let seg_str = segment.to_str().ok_or_else(|| {
                    super::super::invalid(format!("mantle source trust {field} contains non-UTF-8 segment"))
                })?;
                if seg_str.is_empty() || seg_str.contains('\0') {
                    return Err(super::super::invalid(format!("mantle source trust {field} contains invalid segment")));
                }
                current_fd = rustix::fs::openat(&current_fd, seg_str, open_flags, rustix::fs::Mode::empty()).map_err(
                    |error| {
                        super::super::invalid(format!(
                            "mantle source trust {field} segment '{seg_str}' must be a regular non-symlink directory: {error}"
                        ))
                    },
                )?;
            }
            std::path::Component::ParentDir | std::path::Component::CurDir | std::path::Component::Prefix(_) => {
                return Err(super::super::invalid(format!(
                    "mantle source trust {field} must not contain path traversal"
                )));
            }
        }
    }
    debug_assert!(path.is_absolute());
    debug_assert!(!raw.contains('\0'));
    Ok(cap_std::fs::Dir::from_std_file(std::fs::File::from(current_fd)))
}

pub(super) fn measure_regular_binary_path(path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
    use cap_fs_ext::OpenOptionsFollowExt;

    let parent = path
        .parent()
        .ok_or_else(|| super::super::invalid("mantle source trust molten_bin_path has no parent directory"))?;
    let leaf = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| super::super::invalid("mantle source trust molten_bin_path has no UTF-8 file name"))?;
    let dir = open_regular_directory(parent, "molten_bin_path parent")?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    let file = dir.open_with(leaf, &options).map_err(crate::failures::Failure::from)?;
    super::super::measure::hash_regular_file(file.into_std(), super::super::measure::MAX_EXECUTABLE_BYTES)
}
