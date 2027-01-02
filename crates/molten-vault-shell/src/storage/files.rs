//! Symlink-safe bounded file readers, immutable-store guards, and UKI policy loading.

use std::io::Read;

const MAX_UKI_POLICY_BYTES: u64 = 1_048_576;

/// Reject any secret or mutable storage path (`state_dir`, `kek_file`, `iroh_key_file`, etc.)
/// that resides inside an immutable store (`/mantle/store` or `/nix/store`), contains NUL/control
/// bytes, or resolves through an existing ancestor symlink into an immutable store.
///
/// # Errors
/// Returns a diagnostic if `path` is empty, non-UTF-8, contains NUL/control bytes, or points into
/// `/mantle/store` or `/nix/store`.
pub fn reject_immutable_store_path(path: &std::path::Path, label: &str) -> core::result::Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err(format!("{label} path must not be empty"));
    }
    let raw = path.to_str().ok_or_else(|| format!("{label} {} must be valid UTF-8", path.display()))?;
    if molten_vault_core::has_control_or_nul(raw) {
        return Err(format!("{label} {} must not contain NUL or control bytes", path.display()));
    }
    if molten_vault_core::is_immutable_store_path(raw) {
        return Err(format!("{label} {} must not reside inside an immutable store", path.display()));
    }
    let mut cursor = Some(path);
    while let Some(candidate) = cursor {
        if let Ok(canonical) = std::fs::canonicalize(candidate) {
            let canonical_str = canonical
                .to_str()
                .ok_or_else(|| format!("{label} resolved path {} must be valid UTF-8", canonical.display()))?;
            if molten_vault_core::is_immutable_store_path(canonical_str) {
                return Err(format!(
                    "{label} {} resolves inside an immutable store ({})",
                    path.display(),
                    canonical.display()
                ));
            }
            break;
        }
        cursor = candidate.parent().filter(|parent| !parent.as_os_str().is_empty());
    }
    debug_assert!(!molten_vault_core::has_control_or_nul(raw));
    debug_assert!(!molten_vault_core::is_immutable_store_path(raw));
    Ok(())
}

/// Read up to `max_bytes` from a regular file on disk, refusing symlinks.
///
/// # Errors
/// Returns a diagnostic if the path is missing, a symlink, not a regular file, or exceeds
/// `max_bytes`.
pub fn read_bounded_regular_file(path: &std::path::Path, max_bytes: u64) -> core::result::Result<Vec<u8>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|err| format!("cannot inspect {}: {err}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{} must not be a symlink", path.display()));
    }
    if !meta.file_type().is_file() {
        return Err(format!("{} must be a regular file", path.display()));
    }
    let file = std::fs::File::open(path).map_err(|err| format!("cannot open {}: {err}", path.display()))?;
    let opened_meta = file.metadata().map_err(|err| format!("cannot inspect opened {}: {err}", path.display()))?;
    if !opened_meta.file_type().is_file() {
        return Err(format!("{} must be a regular file", path.display()));
    }
    let read_limit_bytes = max_bytes.saturating_add(1);
    let mut out = Vec::new();
    file.take(read_limit_bytes)
        .read_to_end(&mut out)
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    if (out.len() as u64) > max_bytes {
        zeroize::Zeroize::zeroize(&mut out);
        return Err(format!("{} exceeds {max_bytes}-byte bound", path.display()));
    }
    debug_assert!(!meta.file_type().is_symlink());
    debug_assert!((out.len() as u64) <= max_bytes);
    Ok(out)
}

/// Read up to `max_bytes` from a read-only declarative configuration file on disk.
///
/// Accepts either a direct regular file or a symlink chain (such as OnixOS/NixOS `/etc/...`
/// -> `/etc/static/...` -> `/mantle/store/...` or `/nix/store/...`) whose canonical target is a
/// regular file strictly inside `/mantle/store/` or `/nix/store/`. Symlinks targeting any path
/// outside `/mantle/store/` and `/nix/store/` (including path traversal, NUL/control bytes,
/// relative targets, `/tmp`, `/var`, or `/home`) are refused fail-closed.
///
/// # Errors
/// Returns a diagnostic if the path is missing, malformed, a symlink targeting outside
/// `/mantle/store/` and `/nix/store/`, not a regular file, or exceeds `max_bytes`.
pub fn read_bounded_declarative_config_file(
    path: &std::path::Path,
    max_bytes: u64,
) -> core::result::Result<Vec<u8>, String> {
    read_bounded_declarative_config_file_with_roots(path, max_bytes, &molten_vault_core::CANONICAL_STORE_ROOTS)
}

pub(crate) fn read_bounded_declarative_config_file_with_roots(
    path: &std::path::Path,
    max_bytes: u64,
    allowed_roots: &[&str],
) -> core::result::Result<Vec<u8>, String> {
    if path.as_os_str().is_empty() {
        return Err(String::from("declarative config path must not be empty"));
    }
    let raw_path = path
        .to_str()
        .ok_or_else(|| format!("declarative config path {} must be valid UTF-8", path.display()))?;
    if molten_vault_core::has_control_or_nul(raw_path) {
        return Err(format!("declarative config path {} must not contain NUL or control bytes", path.display()));
    }
    if path.components().any(|component| matches!(component, std::path::Component::ParentDir)) {
        return Err(format!("declarative config path {} must not contain path traversal", path.display()));
    }
    let meta = std::fs::symlink_metadata(path).map_err(|err| format!("cannot inspect {}: {err}", path.display()))?;
    if meta.file_type().is_symlink() {
        let link_target =
            std::fs::read_link(path).map_err(|err| format!("cannot read symlink {}: {err}", path.display()))?;
        let link_target_str = link_target.to_str().ok_or_else(|| {
            format!("{} symlink target {} must be valid UTF-8", path.display(), link_target.display())
        })?;
        if molten_vault_core::has_control_or_nul(link_target_str) {
            return Err(format!("{} symlink target must not contain NUL or control bytes", path.display()));
        }
        if link_target.is_absolute()
            && link_target.components().any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err(format!(
                "{} symlink target {} must not contain path traversal",
                path.display(),
                link_target.display()
            ));
        }
        let canonical =
            std::fs::canonicalize(path).map_err(|err| format!("cannot canonicalize {}: {err}", path.display()))?;
        let canonical_str = canonical
            .to_str()
            .ok_or_else(|| format!("{} symlink target {} must be valid UTF-8", path.display(), canonical.display()))?;
        molten_vault_core::validate_canonical_store_subpath_under_roots(canonical_str, allowed_roots).map_err(
            |reason| {
                format!(
                    "{} symlink target {} must reside inside /mantle/store or /nix/store ({reason})",
                    path.display(),
                    canonical.display()
                )
            },
        )?;
        return read_bounded_regular_file(&canonical, max_bytes);
    }
    debug_assert!(!meta.file_type().is_symlink());
    debug_assert!(!molten_vault_core::has_control_or_nul(raw_path));
    read_bounded_regular_file(path, max_bytes)
}

/// Load and validate a JSON [`molten_vault_core::ApprovedUkiPolicy`] file from disk (refusing
/// symlinks outside `/mantle/store/` and `/nix/store/`, and unknown fields).
///
/// # Errors
/// Returns a diagnostic if reading, JSON decoding, or policy validation fails.
pub fn load_uki_policy_file(
    path: &std::path::Path,
) -> core::result::Result<molten_vault_core::ApprovedUkiPolicy, String> {
    let raw = read_bounded_declarative_config_file(path, MAX_UKI_POLICY_BYTES)
        .map_err(|err| format!("cannot read UKI attestation policy file: {err}"))?;
    let policy: molten_vault_core::ApprovedUkiPolicy = serde_json::from_slice(&raw)
        .map_err(|err| format!("UKI attestation policy {} is invalid JSON: {err}", path.display()))?;
    policy
        .validate()
        .map_err(|err| format!("UKI attestation policy {} failed validation: {err}", path.display()))?;
    Ok(policy)
}
