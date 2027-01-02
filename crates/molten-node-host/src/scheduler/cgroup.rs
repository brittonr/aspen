//! Symlink-safe cgroup v2 leaf directory materialization and teardown.

use std::io::Write as _;

use cap_fs_ext::DirExt as _;
use cap_fs_ext::OpenOptionsFollowExt as _;

/// Validate a single-component cgroup leaf directory name (ASCII alphanumeric, `-`, `_`, `.`).
pub fn is_valid_cgroup_leaf(leaf_name: &str) -> bool {
    !leaf_name.is_empty()
        && leaf_name.len() <= 128
        && leaf_name != "."
        && leaf_name != ".."
        && leaf_name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Materialize a symlink-safe cgroup v2 leaf directory under `base_dir` and write optional
/// `cpu.max` and `memory.max` controls.
///
/// Atomically creates the leaf directory (refusing pre-existing leaves to prevent reuse or
/// collision) and rolls back the newly created leaf if writing any control file fails.
///
/// # Errors
/// Returns [`Failure`] if `leaf_name` is invalid, any ancestor of `base_dir` is a symlink,
/// the leaf already exists, or writing any control file fails.
pub fn materialize_cgroup_v2(
    base_dir: &std::path::Path,
    leaf_name: &str,
    cpu_max: Option<&str>,
    memory_max_bytes: Option<u64>,
) -> crate::error::Result<std::path::PathBuf> {
    if !is_valid_cgroup_leaf(leaf_name) {
        return Err(crate::error::Failure::invalid_harness(format!("invalid cgroup v2 leaf name: {leaf_name}")));
    }
    super::probe::validate_no_symlink_ancestors(base_dir, "cgroup v2")?;
    let root = cap_std::fs::Dir::open_ambient_dir(base_dir, cap_std::ambient_authority())
        .map_err(crate::error::Failure::from)?;
    // Atomic create_dir: fail closed if the leaf already exists (no silent reuse).
    root.create_dir(leaf_name).map_err(|err| {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            crate::error::Failure::invalid_harness(format!("cgroup v2 leaf {leaf_name} already exists"))
        } else {
            crate::error::Failure::from(err)
        }
    })?;
    let write_result = (|| -> crate::error::Result<()> {
        let leaf_dir = root.open_dir_nofollow(leaf_name).map_err(crate::error::Failure::from)?;
        if let Some(cpu_quota) = cpu_max {
            write_cgroup_control(&leaf_dir, "cpu.max", cpu_quota.as_bytes())?;
        }
        if let Some(mem_bytes) = memory_max_bytes {
            let rendered = mem_bytes.to_string();
            write_cgroup_control(&leaf_dir, "memory.max", rendered.as_bytes())?;
        }
        Ok(())
    })();
    if let Err(err) = write_result {
        if let Some(cleanup_note) = cleanup_new_leaf(&root, leaf_name) {
            return Err(crate::error::Failure::Io(format!("{err} (rollback cleanup also failed: {cleanup_note})")));
        }
        return Err(err);
    }
    debug_assert!(is_valid_cgroup_leaf(leaf_name));
    debug_assert!(write_result.is_ok());
    Ok(base_dir.join(leaf_name))
}

fn cleanup_new_leaf(root: &cap_std::fs::Dir, leaf_name: &str) -> Option<String> {
    let mut notes = Vec::new();
    if let Ok(leaf_dir) = root.open_dir_nofollow(leaf_name) {
        for control in ["cpu.max", "memory.max"] {
            let Ok(meta) = leaf_dir.symlink_metadata(control) else {
                continue;
            };
            let is_regular = !meta.file_type().is_symlink() && meta.is_file();
            if is_regular
                && let Err(err) = leaf_dir.remove_file(control)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                notes.push(format!("remove {control}: {err}"));
            }
        }
    }
    if let Err(err) = root.remove_dir(leaf_name)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        notes.push(format!("remove dir {leaf_name}: {err}"));
    }
    debug_assert!(is_valid_cgroup_leaf(leaf_name));
    debug_assert!(notes.len() <= 3);
    if notes.is_empty() { None } else { Some(notes.join("; ")) }
}

/// Tear down a cgroup v2 leaf directory previously materialized under `base_dir` without
/// following symlinks.
///
/// Propagates any error (such as `EBUSY`, `ENOTEMPTY`, or `EACCES`) fail-closed.
///
/// # Errors
/// Returns [`Failure`] if `leaf_name` is invalid, any ancestor of `base_dir` is a symlink,
/// or removing control files or the leaf directory fails.
pub fn teardown_cgroup_v2(base_dir: &std::path::Path, leaf_name: &str) -> crate::error::Result<bool> {
    if !is_valid_cgroup_leaf(leaf_name) {
        return Err(crate::error::Failure::invalid_harness(format!("invalid cgroup v2 leaf name: {leaf_name}")));
    }
    if let Err(err) = std::fs::symlink_metadata(base_dir)
        && err.kind() == std::io::ErrorKind::NotFound
    {
        return Ok(false);
    }
    super::probe::validate_no_symlink_ancestors(base_dir, "cgroup v2")?;
    let root = cap_std::fs::Dir::open_ambient_dir(base_dir, cap_std::ambient_authority())
        .map_err(crate::error::Failure::from)?;
    let leaf_meta = match root.symlink_metadata(leaf_name) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(crate::error::Failure::from(err)),
    };
    if leaf_meta.file_type().is_symlink() || !leaf_meta.is_dir() {
        return Err(crate::error::Failure::invalid_harness(format!(
            "refusing to tear down non-directory cgroup leaf {leaf_name}"
        )));
    }
    let leaf_dir = root.open_dir_nofollow(leaf_name).map_err(crate::error::Failure::from)?;
    for control in ["cpu.max", "memory.max"] {
        match leaf_dir.symlink_metadata(control) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err(crate::error::Failure::invalid_harness(format!(
                        "cgroup control {control} in leaf {leaf_name} is not a regular file"
                    )));
                }
                leaf_dir.remove_file(control).map_err(crate::error::Failure::from)?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(crate::error::Failure::from(err)),
        }
    }
    drop(leaf_dir);
    debug_assert!(is_valid_cgroup_leaf(leaf_name));
    debug_assert!(leaf_meta.is_dir() && !leaf_meta.file_type().is_symlink());
    match root.remove_dir(leaf_name) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(crate::error::Failure::from(err)),
    }
}

/// Validate that `base_dir` has no symlink ancestors and `base_dir/<leaf_name>` is an existing
/// non-symlink cgroup v2 leaf directory whose `cgroup.procs` (if present) is a regular file.
///
/// # Errors
/// Returns [`Failure`] if `leaf_name` is invalid, any ancestor of `base_dir` is a symlink,
/// `base_dir/<leaf_name>` does not exist or is not a real directory, or `cgroup.procs` is a
/// symlink or non-file.
pub fn validate_cgroup_v2_leaf(
    base_dir: &std::path::Path,
    leaf_name: &str,
) -> crate::error::Result<std::path::PathBuf> {
    if !is_valid_cgroup_leaf(leaf_name) {
        return Err(crate::error::Failure::invalid_harness(format!("invalid cgroup v2 leaf name: {leaf_name}")));
    }
    super::probe::validate_no_symlink_ancestors(base_dir, "cgroup v2")?;
    let root = cap_std::fs::Dir::open_ambient_dir(base_dir, cap_std::ambient_authority())
        .map_err(crate::error::Failure::from)?;
    let leaf_meta = root.symlink_metadata(leaf_name).map_err(crate::error::Failure::from)?;
    if leaf_meta.file_type().is_symlink() || !leaf_meta.is_dir() {
        return Err(crate::error::Failure::invalid_harness(format!(
            "cgroup v2 leaf {leaf_name} must be a non-symlink directory"
        )));
    }
    let leaf_dir = root.open_dir_nofollow(leaf_name).map_err(crate::error::Failure::from)?;
    match leaf_dir.symlink_metadata("cgroup.procs") {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Err(crate::error::Failure::invalid_harness(format!(
                "cgroup control cgroup.procs in leaf {leaf_name} must be a regular file"
            )));
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(crate::error::Failure::from(err)),
    }
    debug_assert!(is_valid_cgroup_leaf(leaf_name));
    debug_assert!(leaf_meta.is_dir() && !leaf_meta.file_type().is_symlink());
    Ok(base_dir.join(leaf_name))
}

/// Enroll `pid` into `base_dir/<leaf_name>/cgroup.procs` without following symlinks.
///
/// # Errors
/// Returns [`Failure`] if `pid == 0`, `leaf_name` is invalid, any ancestor or target component is
/// a symlink, or writing `cgroup.procs` fails.
pub fn enroll_pid_in_cgroup_v2(
    base_dir: &std::path::Path,
    leaf_name: &str,
    pid: u32,
) -> crate::error::Result<std::path::PathBuf> {
    if pid == 0 {
        return Err(crate::error::Failure::invalid_harness("cannot enroll pid 0 into cgroup v2"));
    }
    let leaf_path = validate_cgroup_v2_leaf(base_dir, leaf_name)?;
    let root = cap_std::fs::Dir::open_ambient_dir(base_dir, cap_std::ambient_authority())
        .map_err(crate::error::Failure::from)?;
    let leaf_dir = root.open_dir_nofollow(leaf_name).map_err(crate::error::Failure::from)?;
    let mut opts = cap_std::fs::OpenOptions::new();
    opts.write(true).create(true).follow(cap_fs_ext::FollowSymlinks::No);
    let mut file = leaf_dir.open_with("cgroup.procs", &opts).map_err(crate::error::Failure::from)?;
    let rendered = format!("{pid}\n");
    file.write_all(rendered.as_bytes()).map_err(crate::error::Failure::from)?;
    file.flush().map_err(crate::error::Failure::from)?;
    Ok(leaf_path)
}

fn write_cgroup_control(dir: &cap_std::fs::Dir, filename: &str, bytes: &[u8]) -> crate::error::Result<()> {
    if let Ok(meta) = dir.symlink_metadata(filename)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(crate::error::Failure::invalid_harness(format!(
            "cgroup control {filename} must be a regular file"
        )));
    }
    let mut opts = cap_std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true).follow(cap_fs_ext::FollowSymlinks::No);
    let mut file = dir.open_with(filename, &opts).map_err(crate::error::Failure::from)?;
    file.write_all(bytes).map_err(crate::error::Failure::from)?;
    file.flush().map_err(crate::error::Failure::from)
}
