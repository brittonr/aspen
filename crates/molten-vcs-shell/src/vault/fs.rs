//! Fail-closed symlink-rejecting filesystem helpers and bounded regular-file reads.

use std::io::Read;

/// Reads a regular, non-symlink file strictly bounded to at most `max_bytes`.
///
/// Fails closed with `SymlinkRejected` if `path` is a symlink or non-regular file, and with
/// `ModelError::PayloadTooLarge` if either `metadata.len()` or the bytes read via
/// `Read::take(max_bytes + 1)` exceed `max_bytes`.
pub fn read_regular_file_bounded(
    path: &std::path::Path,
    max_bytes: u64,
    kind: &str,
) -> Result<Vec<u8>, super::fault::RepositoryStoreError> {
    let meta = std::fs::symlink_metadata(path).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("symlink_metadata {}", path.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(super::fault::RepositoryStoreError::SymlinkRejected {
            path: path.display().to_string(),
        });
    }
    let max_bytes_usize = usize::try_from(max_bytes).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("convert max_bytes for {}", path.display()),
        message: err.to_string(),
    })?;
    let meta_len = match usize::try_from(meta.len()) {
        Ok(len) if len <= max_bytes_usize => len,
        Ok(len) => {
            return Err(super::fault::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
                kind: kind.to_string(),
                actual: len,
                max: max_bytes_usize,
            }));
        }
        Err(_) => {
            return Err(super::fault::RepositoryStoreError::Io {
                context: format!("file length exceeds addressable usize {}", path.display()),
                message: format!("length {} exceeds usize::MAX", meta.len()),
            });
        }
    };
    let file = std::fs::File::open(path).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("open {}", path.display()),
        message: err.to_string(),
    })?;
    let mut limited = file.take(max_bytes.saturating_add(1));
    let mut bytes = Vec::with_capacity(meta_len);
    limited.read_to_end(&mut bytes).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("read {}", path.display()),
        message: err.to_string(),
    })?;
    if bytes.len() > max_bytes_usize {
        return Err(super::fault::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
            kind: kind.to_string(),
            actual: bytes.len(),
            max: max_bytes_usize,
        }));
    }
    debug_assert!(meta.file_type().is_file());
    debug_assert!(bytes.len() <= max_bytes_usize);
    Ok(bytes)
}

/// Ensures `path` is not a symlink (if it exists).
pub fn reject_if_symlink(path: &std::path::Path) -> Result<(), super::fault::RepositoryStoreError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(super::fault::RepositoryStoreError::SymlinkRejected {
            path: path.display().to_string(),
        }),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(super::fault::RepositoryStoreError::Io {
            context: format!("symlink_metadata {}", path.display()),
            message: err.to_string(),
        }),
    }
}

pub(crate) fn read_non_symlink_metadata(
    path: &std::path::Path,
) -> Result<std::fs::Metadata, super::fault::RepositoryStoreError> {
    let meta = std::fs::symlink_metadata(path).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("symlink_metadata {}", path.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() {
        return Err(super::fault::RepositoryStoreError::SymlinkRejected {
            path: path.display().to_string(),
        });
    }
    Ok(meta)
}

/// Creates directory `dir` (and parents) while verifying `dir` itself is not a symlink.
pub fn ensure_dir_no_symlink(dir: &std::path::Path) -> Result<(), super::fault::RepositoryStoreError> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            return Err(super::fault::RepositoryStoreError::SymlinkRejected {
                path: dir.display().to_string(),
            });
        }
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("create_dir_all {}", dir.display()),
        message: err.to_string(),
    })?;
    let meta = std::fs::symlink_metadata(dir).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("verify dir {}", dir.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(super::fault::RepositoryStoreError::SymlinkRejected {
            path: dir.display().to_string(),
        });
    }
    debug_assert!(!meta.file_type().is_symlink());
    debug_assert!(meta.file_type().is_dir());
    Ok(())
}

/// Validates `rel_path` and checks every existing path component beneath `base_dir` is NOT a
/// symlink.
pub fn resolve_safe_child_path(
    base_dir: &std::path::Path,
    rel_path: &str,
) -> Result<std::path::PathBuf, super::fault::RepositoryStoreError> {
    molten_vcs_core::validate_relative_path(rel_path)?;
    reject_if_symlink(base_dir)?;
    let mut cursor = base_dir.to_path_buf();
    for segment in rel_path.split('/') {
        cursor.push(segment);
        reject_if_symlink(&cursor)?;
    }
    Ok(cursor)
}

/// Safely creates parent directories and writes `bytes` to `base_dir / rel_path`, rejecting
/// symlinks.
pub fn write_verified_file(
    base_dir: &std::path::Path,
    rel_path: &str,
    bytes: &[u8],
) -> Result<std::path::PathBuf, super::fault::RepositoryStoreError> {
    let dest = resolve_safe_child_path(base_dir, rel_path)?;
    if let Some(parent) = dest.parent() {
        let mut cursor = base_dir.to_path_buf();
        if let Ok(rel_parent) = parent.strip_prefix(base_dir) {
            for comp in rel_parent.components() {
                cursor.push(comp);
                ensure_dir_no_symlink(&cursor)?;
            }
        }
    }
    reject_if_symlink(&dest)?;
    std::fs::write(&dest, bytes).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("write materialized file {}", dest.display()),
        message: err.to_string(),
    })?;
    Ok(dest)
}
