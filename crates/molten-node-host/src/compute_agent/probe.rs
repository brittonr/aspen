//! Bounded, symlink-safe host sysfs/procfs/devfs inspection and clock helpers.

use std::io::Read as _;

/// Unix epoch time in whole seconds read from an explicit [`cap_std::time::SystemClock`].
#[must_use]
pub fn epoch_seconds_from_clock(clock: &cap_std::time::SystemClock) -> u64 {
    clock
        .now()
        .into_std()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Unix epoch time in milliseconds read from an explicit [`cap_std::time::SystemClock`].
#[must_use]
pub fn epoch_millis_from_clock(clock: &cap_std::time::SystemClock) -> u64 {
    clock.now().into_std().duration_since(std::time::UNIX_EPOCH).map_or(0, |duration| {
        duration.as_secs().saturating_mul(1_000).saturating_add(u64::from(duration.subsec_millis()))
    })
}

/// Current Unix epoch time in whole seconds (monotonic-clamped to `0` before Unix epoch).
#[must_use]
pub fn now_epoch_seconds() -> u64 {
    let clock = cap_std::time::SystemClock::new(cap_std::ambient_authority());
    epoch_seconds_from_clock(&clock)
}

/// Current Unix epoch time in milliseconds (monotonic-clamped to `0` before Unix epoch).
#[must_use]
pub fn now_epoch_millis() -> u64 {
    let clock = cap_std::time::SystemClock::new(cap_std::ambient_authority());
    epoch_millis_from_clock(&clock)
}

/// Read the local kernel hostname from `/proc/sys/kernel/hostname` (bounded).
#[must_use]
pub fn read_hostname() -> String {
    read_bounded_text(std::path::Path::new("/proc/sys/kernel/hostname"), 256)
        .map(|raw| raw.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| String::from("unknown-host"))
}

/// Read at most `max_bytes` UTF-8 text from a `/proc`, `/sys`, or regular file.
///
/// Rejects non-existent paths, device nodes/FIFOs, and payloads exceeding the cap.
#[must_use]
pub fn read_bounded_text(path: &std::path::Path, max_bytes: u64) -> Option<String> {
    let cap = usize::try_from(max_bytes)
        .unwrap_or(super::MAX_HOST_PROBE_FILE_BYTES)
        .min(super::MAX_HOST_PROBE_FILE_BYTES);
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let limit = u64::try_from(cap.saturating_add(1)).ok()?;
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf).ok()?;
    if buf.len() > cap {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// Read bounded bytes from a `/proc/device-tree/*` property, replacing interior NULs with
/// spaces.
#[must_use]
pub fn read_bounded_nul_separated_text(path: &std::path::Path, max_bytes: u64) -> Option<String> {
    let cap = usize::try_from(max_bytes)
        .unwrap_or(super::MAX_HOST_PROBE_FILE_BYTES)
        .min(super::MAX_HOST_PROBE_FILE_BYTES);
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let limit = u64::try_from(cap.saturating_add(1)).ok()?;
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf).ok()?;
    if buf.len() > cap {
        return None;
    }
    let mut out = String::with_capacity(buf.len());
    for &byte in &buf {
        if byte == 0 {
            out.push(' ');
        } else if byte.is_ascii_graphic() || byte == b' ' {
            out.push(char::from(byte));
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

/// List directory entry names in lexicographical order, bounded to `max_entries`.
///
/// Uses `cap_std::fs::Dir` so enumeration is explicit and sorted deterministically.
#[must_use]
pub fn list_dir_names_sorted(path: &std::path::Path, max_entries: u64) -> Vec<String> {
    list_dir_names_with_prefix_sorted(path, "", max_entries)
}

/// List directory entry names matching `prefix` in lexicographical order, bounded to
/// `max_entries`.
///
/// Filters by `prefix` BEFORE capping so large directories (such as `/dev` or
/// `/sys/devices/system/cpu`) never drop matching entries due to unrelated siblings.
#[must_use]
pub fn list_dir_names_with_prefix_sorted(path: &std::path::Path, prefix: &str, max_entries: u64) -> Vec<String> {
    const MAX_DIR_SCAN_ENTRIES: usize = 4_096;
    let cap = usize::try_from(max_entries)
        .unwrap_or(super::MAX_HOST_PROBE_ENTRIES)
        .min(super::MAX_HOST_PROBE_ENTRIES);
    let Ok(dir) = cap_std::fs::Dir::open_ambient_dir(path, cap_std::ambient_authority()) else {
        return Vec::new();
    };
    let Ok(iter) = dir.read_dir(".") else {
        return Vec::new();
    };
    let mut names = Vec::with_capacity(cap.min(MAX_DIR_SCAN_ENTRIES));
    for (scanned, entry) in iter.flatten().enumerate() {
        if scanned >= MAX_DIR_SCAN_ENTRIES || names.len() >= MAX_DIR_SCAN_ENTRIES {
            break;
        }
        if let Some(name) = entry.file_name().to_str()
            && name.starts_with(prefix)
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    names.truncate(cap);
    names
}

/// Check whether `path` exists as a non-symlink device node (or regular file on non-Unix).
#[must_use]
pub fn is_device_node_present(path: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || meta.is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt as _;
        meta.file_type().is_char_device() || meta.file_type().is_block_device()
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// Read the basename of a sysfs symlink (for example `/sys/class/accel/accel0/device/driver`)
/// without traversing or opening its target.
#[must_use]
pub fn read_symlink_basename(path: &std::path::Path) -> Option<String> {
    let target = std::fs::read_link(path).ok()?;
    target.file_name()?.to_str().map(String::from)
}

/// Verify that `base_dir` and every non-empty ancestor component on disk is a real directory
/// and never a symlink.
pub(crate) fn validate_no_symlink_ancestors(base_dir: &std::path::Path, label: &str) -> crate::error::Result<()> {
    if base_dir.as_os_str().is_empty() {
        return Err(crate::error::Failure::invalid_harness(format!("{label} base path must not be empty")));
    }
    for ancestor in base_dir.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        let meta = std::fs::symlink_metadata(ancestor).map_err(crate::error::Failure::from)?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(crate::error::Failure::invalid_harness(format!(
                "{label} path component {} must be a non-symlink directory",
                ancestor.display()
            )));
        }
    }
    Ok(())
}
