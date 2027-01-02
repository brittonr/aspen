//! Symlink-safe, bounded atomic compute-offer file publication.

use std::io::Write as _;

use cap_fs_ext::OpenOptionsFollowExt as _;

const MAX_OFFER_TMP_ATTEMPTS: usize = 16;

/// Ensure `parent` and every ancestor component on disk is a real non-symlink directory,
/// creating missing directory levels fail-closed without traversing symlinks.
fn ensure_no_symlink_parent_dirs(parent: &std::path::Path) -> crate::error::Result<()> {
    let mut prefix = std::path::PathBuf::new();
    for component in parent.components() {
        if matches!(component, std::path::Component::ParentDir) {
            return Err(crate::error::Failure::invalid_harness("compute offer path must not contain '..' components"));
        }
        prefix.push(component);
        if matches!(
            component,
            std::path::Component::RootDir | std::path::Component::Prefix(_) | std::path::Component::CurDir
        ) {
            continue;
        }
        match std::fs::symlink_metadata(&prefix) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(crate::error::Failure::invalid_harness(format!(
                        "compute offer ancestor {} must be a non-symlink directory",
                        prefix.display()
                    )));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt as _;
                    std::fs::DirBuilder::new().mode(0o755).create(&prefix).map_err(crate::error::Failure::from)?;
                }
                #[cfg(not(unix))]
                {
                    std::fs::create_dir(&prefix).map_err(crate::error::Failure::from)?;
                }
                let created_meta = std::fs::symlink_metadata(&prefix).map_err(crate::error::Failure::from)?;
                if created_meta.file_type().is_symlink() || !created_meta.is_dir() {
                    return Err(crate::error::Failure::invalid_harness(format!(
                        "created compute offer ancestor {} is not a non-symlink directory",
                        prefix.display()
                    )));
                }
                #[cfg(unix)]
                {
                    use cap_std::fs::PermissionsExt as _;
                    let created_dir = cap_std::fs::Dir::open_ambient_dir(&prefix, cap_std::ambient_authority())
                        .map_err(crate::error::Failure::from)?;
                    created_dir
                        .set_permissions(".", cap_std::fs::Permissions::from_mode(0o755))
                        .map_err(crate::error::Failure::from)?;
                }
            }
            Err(err) => return Err(crate::error::Failure::from(err)),
        }
    }
    debug_assert_eq!(prefix, parent);
    debug_assert!(!parent.as_os_str().is_empty());
    super::probe::validate_no_symlink_ancestors(parent, "compute offer")
}

fn create_unique_offer_stage(
    parent_dir: &cap_std::fs::Dir,
    file_name: &str,
    mut next_seq: impl FnMut() -> u64,
) -> crate::error::Result<(String, cap_std::fs::File)> {
    let mut opts = cap_std::fs::OpenOptions::new();
    opts.write(true).create_new(true).follow(cap_fs_ext::FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt as _;
        opts.mode(0o644);
    }

    for _ in 0..MAX_OFFER_TMP_ATTEMPTS {
        let seq = next_seq();
        let tmp_name = format!(".{file_name}.tmp-{}-{seq}", std::process::id());
        match parent_dir.open_with(&tmp_name, &opts) {
            Ok(file) => {
                debug_assert!(tmp_name.starts_with('.'));
                debug_assert!(!file_name.is_empty());
                return Ok((tmp_name, file));
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(crate::error::Failure::from(err)),
        }
    }
    Err(crate::error::Failure::invalid_harness(format!(
        "exhausted {MAX_OFFER_TMP_ATTEMPTS} unique temporary filenames while publishing compute offer {file_name}"
    )))
}

/// Symlink-safe, bounded (`<= 65,536` bytes), atomic compute-offer file publisher.
///
/// Walks every ancestor of `offer_path` to reject symlinks, refuses to follow or overwrite a
/// symlink or non-regular target, writes to a unique sibling temp file (`0644` permissions on
/// Unix) with `sync_all`, and atomically renames over `offer_path`.
///
/// # Errors
/// Returns [`Failure`] if `bytes` is empty or exceeds [`MAX_COMPUTE_OFFER_PUBLISH_BYTES`], any
/// ancestor or target is a symlink or non-regular file, or filesystem operations fail.
pub fn publish_compute_offer_atomic(offer_path: &std::path::Path, bytes: &[u8]) -> crate::error::Result<u64> {
    static TMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    publish_compute_offer_atomic_with_seq(offer_path, bytes, || {
        TMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    })
}

pub(super) fn publish_compute_offer_atomic_with_seq(
    offer_path: &std::path::Path,
    bytes: &[u8],
    next_seq: impl FnMut() -> u64,
) -> crate::error::Result<u64> {
    if bytes.is_empty() || bytes.len() > super::MAX_COMPUTE_OFFER_PUBLISH_BYTES {
        return Err(crate::error::Failure::invalid_harness(format!(
            "compute offer payload ({} bytes) must be within 1..={} bytes",
            bytes.len(),
            super::MAX_COMPUTE_OFFER_PUBLISH_BYTES
        )));
    }
    if offer_path.as_os_str().is_empty() {
        return Err(crate::error::Failure::invalid_harness("compute offer path must not be empty"));
    }
    if offer_path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(crate::error::Failure::invalid_harness("compute offer path must not contain '..' components"));
    }
    let Some(file_name) = offer_path.file_name().and_then(std::ffi::OsStr::to_str) else {
        return Err(crate::error::Failure::invalid_harness("compute offer path must end with a valid UTF-8 filename"));
    };
    let is_dot_name = file_name.is_empty() || file_name == "." || file_name == "..";
    let has_bad_chars =
        file_name.contains('/') || file_name.contains('\\') || file_name.bytes().any(|b| b.is_ascii_control());
    if is_dot_name || has_bad_chars {
        return Err(crate::error::Failure::invalid_harness(format!("invalid compute offer filename: {file_name}")));
    }
    let parent = offer_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));

    ensure_no_symlink_parent_dirs(parent)?;
    let parent_dir = cap_std::fs::Dir::open_ambient_dir(parent, cap_std::ambient_authority())
        .map_err(crate::error::Failure::from)?;
    reject_symlink_or_non_regular_target(&parent_dir, file_name, offer_path)?;

    // Exclusively create the stage file BEFORE installing any cleanup unlink so a colliding
    // pre-existing file or symlink is never unlinked on AlreadyExists.
    let (tmp_name, mut file) = create_unique_offer_stage(&parent_dir, file_name, next_seq)?;
    let write_result = (|| -> crate::error::Result<()> {
        file.write_all(bytes).map_err(crate::error::Failure::from)?;
        #[cfg(unix)]
        {
            use cap_std::fs::PermissionsExt as _;
            file.set_permissions(cap_std::fs::Permissions::from_mode(0o644))
                .map_err(crate::error::Failure::from)?;
        }
        file.sync_all().map_err(crate::error::Failure::from)?;
        Ok(())
    })();
    drop(file);
    if let Err(err) = write_result {
        return Err(remove_stage_on_error(&parent_dir, &tmp_name, err));
    }

    if let Err(err) = reject_symlink_or_non_regular_target(&parent_dir, file_name, offer_path) {
        return Err(remove_stage_on_error(&parent_dir, &tmp_name, err));
    }
    if let Err(err) = parent_dir.rename(&tmp_name, &parent_dir, file_name) {
        return Err(remove_stage_on_error(&parent_dir, &tmp_name, crate::error::Failure::from(err)));
    }
    debug_assert!(!bytes.is_empty() && bytes.len() <= super::MAX_COMPUTE_OFFER_PUBLISH_BYTES);
    debug_assert!(!file_name.is_empty());
    u64::try_from(bytes.len())
        .map_err(|_| crate::error::Failure::invalid_harness("compute offer payload length overflow"))
}

fn remove_stage_on_error(
    parent_dir: &cap_std::fs::Dir,
    tmp_name: &str,
    primary: crate::error::Failure,
) -> crate::error::Failure {
    match parent_dir.remove_file(tmp_name) {
        Ok(()) => primary,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => primary,
        Err(cleanup_err) => {
            crate::error::Failure::Io(format!("{primary} (failed to remove temp stage {tmp_name}: {cleanup_err})"))
        }
    }
}

fn reject_symlink_or_non_regular_target(
    parent_dir: &cap_std::fs::Dir,
    file_name: &str,
    offer_path: &std::path::Path,
) -> crate::error::Result<()> {
    match parent_dir.symlink_metadata(file_name) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(crate::error::Failure::invalid_harness(format!(
                    "refusing to overwrite symlink or non-regular file at compute offer path {}",
                    offer_path.display()
                )));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(crate::error::Failure::from(err)),
    }
}
