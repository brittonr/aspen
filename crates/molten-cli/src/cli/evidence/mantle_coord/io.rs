//! Fail-closed filesystem validation, state locking, bounded JSON reading, and atomic writes for
//! `molten mantle-coord`.

use super::args::COORD_LOCK_FILE;
use super::args::MANTLE_COORD_DIR;
use super::args::MAX_DIR_ENTRIES;
use super::args::MAX_JSON_FILE_BYTES;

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
    let coord_dir = state_root.join(MANTLE_COORD_DIR);
    check_optional_regular_dir(&coord_dir, MANTLE_COORD_DIR)?;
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
    let coord_dir = state_root.join(MANTLE_COORD_DIR);
    check_optional_regular_dir(&coord_dir, MANTLE_COORD_DIR)?;
    let lock_path = coord_dir.join(COORD_LOCK_FILE);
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

pub(super) fn list_json_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::new();
    let mut visited: usize = 0;
    for entry in std::fs::read_dir(dir).map_err(molten::failures::Failure::from)? {
        visited += 1;
        if visited > MAX_DIR_ENTRIES {
            return Err(invalid(format!("directory {} exceeds {MAX_DIR_ENTRIES} entry bound", dir.display())));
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
        if name.starts_with('.') || !name.ends_with(".json") {
            continue;
        }
        if !file_type.is_file() {
            return Err(invalid(format!("expected regular file for JSON artifact {}", entry.path().display())));
        }
        out.push(entry.path());
    }
    Ok(out)
}

pub(super) fn strip_optional_b3_prefix(raw: &str) -> String {
    raw.strip_prefix("b3:").unwrap_or(raw).to_owned()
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

pub(super) fn read_bounded_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> molten::failures::Result<T> {
    let file = open_regular_nofollow_readonly(path, "JSON artifact")?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_JSON_FILE_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > MAX_JSON_FILE_BYTES {
        return Err(invalid(format!("JSON file {} exceeds {MAX_JSON_FILE_BYTES} byte bound", path.display())));
    }
    serde_json::from_slice(&bytes).map_err(|error| invalid(format!("parse JSON {}: {error}", path.display())))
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
    if write_result.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    write_result
}

pub(super) fn invalid(message: impl Into<String>) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}
