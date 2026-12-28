//! Fail-closed symlink-rejecting filesystem helpers and bounded regular-file reads.

use std::fs;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

use molten_vcs_core::VcsModelError;
use molten_vcs_core::validate_relative_path;

use super::error::VcsStoreError;

/// Reads a regular, non-symlink file strictly bounded to at most `max_bytes`.
///
/// Fails closed with `SymlinkRejected` if `path` is a symlink or non-regular file, and with
/// `VcsModelError::PayloadTooLarge` if either `metadata.len()` or the bytes read via
/// `Read::take(max_bytes + 1)` exceed `max_bytes`.
pub fn read_regular_file_bounded(path: &Path, max_bytes: usize, kind: &str) -> Result<Vec<u8>, VcsStoreError> {
    let meta = fs::symlink_metadata(path).map_err(|err| VcsStoreError::Io {
        context: format!("symlink_metadata {}", path.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(VcsStoreError::SymlinkRejected {
            path: path.display().to_string(),
        });
    }
    if meta.len() > max_bytes as u64 {
        return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
            kind: kind.to_string(),
            actual: usize::try_from(meta.len()).unwrap_or(usize::MAX),
            max: max_bytes,
        }));
    }
    let file = File::open(path).map_err(|err| VcsStoreError::Io {
        context: format!("open {}", path.display()),
        message: err.to_string(),
    })?;
    let mut limited = file.take((max_bytes as u64).saturating_add(1));
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0).min(max_bytes));
    limited.read_to_end(&mut bytes).map_err(|err| VcsStoreError::Io {
        context: format!("read {}", path.display()),
        message: err.to_string(),
    })?;
    if bytes.len() > max_bytes {
        return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
            kind: kind.to_string(),
            actual: bytes.len(),
            max: max_bytes,
        }));
    }
    Ok(bytes)
}

/// Ensures `path` is not a symlink (if it exists).
pub fn reject_if_symlink(path: &Path) -> Result<(), VcsStoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(VcsStoreError::SymlinkRejected {
            path: path.display().to_string(),
        }),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(VcsStoreError::Io {
            context: format!("symlink_metadata {}", path.display()),
            message: err.to_string(),
        }),
    }
}

/// Creates directory `dir` (and parents) while verifying `dir` itself is not a symlink.
pub fn ensure_dir_no_symlink(dir: &Path) -> Result<(), VcsStoreError> {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            return Err(VcsStoreError::SymlinkRejected {
                path: dir.display().to_string(),
            });
        }
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|err| VcsStoreError::Io {
        context: format!("create_dir_all {}", dir.display()),
        message: err.to_string(),
    })?;
    let meta = fs::symlink_metadata(dir).map_err(|err| VcsStoreError::Io {
        context: format!("verify dir {}", dir.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(VcsStoreError::SymlinkRejected {
            path: dir.display().to_string(),
        });
    }
    Ok(())
}

/// Validates `rel_path` and checks every existing path component beneath `base_dir` is NOT a
/// symlink.
pub fn resolve_safe_child_path(base_dir: &Path, rel_path: &str) -> Result<PathBuf, VcsStoreError> {
    validate_relative_path(rel_path)?;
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
pub fn write_verified_file(base_dir: &Path, rel_path: &str, bytes: &[u8]) -> Result<PathBuf, VcsStoreError> {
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
    fs::write(&dest, bytes).map_err(|err| VcsStoreError::Io {
        context: format!("write materialized file {}", dest.display()),
        message: err.to_string(),
    })?;
    Ok(dest)
}
