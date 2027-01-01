pub(super) fn read_json(root: &cap_std::fs::Dir, path: &std::path::Path) -> Result<serde_json::Value, String> {
    let bytes = read_bounded(root, path, 4_194_304)?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

pub(super) fn read_bounded(root: &cap_std::fs::Dir, path: &std::path::Path, bound: u64) -> Result<Vec<u8>, String> {
    relative(path)?;
    let file = root.open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, bound.saturating_add(1)), &mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > bound {
        return Err("evidence member byte bound exceeded".into());
    }
    Ok(bytes)
}

pub(super) fn relative(path: &std::path::Path) -> Result<(), String> {
    if path.as_os_str().is_empty() || !path.components().all(|part| matches!(part, std::path::Component::Normal(_))) {
        return Err("evidence path must be relative without traversal".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn command_path(file: &impl std::os::fd::AsRawFd) -> Result<std::path::PathBuf, String> {
    let descriptor = std::os::fd::AsRawFd::as_raw_fd(file);
    Ok(std::path::PathBuf::from(format!("/proc/{}/fd/{descriptor}", std::process::id())))
}

/// A trailing slash resolves the procfs link to the already-open directory itself, so a verifier
/// that refuses symlinked roots still receives exactly this capability, not a re-resolved path.
pub(super) fn directory_path(directory: &cap_std::fs::Dir) -> Result<std::path::PathBuf, String> {
    let mut path = command_path(directory)?.into_os_string();
    path.push("/");
    Ok(path.into())
}

#[cfg(not(target_os = "linux"))]
pub(super) fn command_path<T>(_: &T) -> Result<std::path::PathBuf, String> {
    Err("external evidence capability path requires Linux procfs".into())
}
