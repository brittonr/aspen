pub(super) const MAX_JOIN_TOKEN_BYTES: u64 = 64 * 1024;
pub(super) const MAX_JOIN_LEDGER_BYTES: u64 = 16 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JoinTokenWire {
    pub(super) token_id: String,
    pub(super) cluster_id: String,
    pub(super) role: String,
    pub(super) expires_at_epoch: u64,
    pub(super) nonce_blake3: String,
    pub(super) issuer_ref: String,
    pub(super) digest_blake3: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JoinLedgerWire {
    pub(super) cluster_id: String,
    pub(super) redemptions: Vec<JoinRedemptionWire>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JoinRedemptionWire {
    pub(super) token_id: String,
    pub(super) cluster_id: String,
    pub(super) node_id: String,
    pub(super) role: String,
    pub(super) nonce_blake3: String,
    pub(super) redeemed_at_epoch: u64,
    pub(super) token_digest_blake3: String,
}

pub(super) struct JoinLedgerLock {
    path: std::path::PathBuf,
}

impl JoinLedgerLock {
    pub(super) fn acquire(state_root: &std::path::Path) -> molten::failures::Result<Self> {
        let lock_path = state_root.join(".join-ledger.lock");
        if let Ok(meta) = std::fs::symlink_metadata(&lock_path)
            && meta.file_type().is_symlink()
        {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "join-ledger lock path {} must not be a symlink",
                lock_path.display()
            )));
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&lock_path).map_err(|err| {
            molten::failures::Failure::invalid_harness(format!(
                "cannot acquire exclusive join-ledger lock {}: {err}",
                lock_path.display()
            ))
        })?;
        debug_assert!(lock_path.exists());
        debug_assert!(lock_path.starts_with(state_root));
        Ok(Self { path: lock_path })
    }
}

impl Drop for JoinLedgerLock {
    fn drop(&mut self) {
        if let Err(err) = std::fs::remove_file(&self.path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("warning: failed to remove join-ledger lock {}: {err}", self.path.display());
        }
    }
}

pub(super) fn read_bounded_regular_text(path: &std::path::Path, max_bytes: u64) -> molten::failures::Result<String> {
    use std::io::Read as _;

    let meta = std::fs::symlink_metadata(path).map_err(molten::failures::Failure::from)?;
    if meta.file_type().is_symlink() {
        return Err(molten::failures::Failure::invalid_harness(format!("refusing symlink path {}", path.display())));
    }
    if !meta.file_type().is_file() {
        return Err(molten::failures::Failure::invalid_harness(format!("expected regular file at {}", path.display())));
    }
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if (bytes.len() as u64) > max_bytes {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "{} exceeds {max_bytes}-byte bound",
            path.display()
        )));
    }
    debug_assert!((bytes.len() as u64) <= max_bytes);
    debug_assert!(meta.file_type().is_file());
    String::from_utf8(bytes).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("{} is not valid UTF-8: {err}", path.display()))
    })
}

pub(super) fn write_atomic_0600(path: &std::path::Path, contents: &[u8]) -> molten::failures::Result<()> {
    use std::io::Write as _;

    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "refusing to overwrite symlink at {}",
            path.display()
        )));
    }
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("atomic write target requires a parent dir"))?;
    let leaf = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("atomic write target requires valid UTF-8 leaf"))?;
    let temp_path = parent.join(format!(".{leaf}.tmp.{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp_path).map_err(molten::failures::Failure::from)?;
    if let Err(err) = file.write_all(contents).and_then(|()| file.sync_all()) {
        drop(file);
        if let Err(cleanup_err) = std::fs::remove_file(&temp_path)
            && cleanup_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "{err}; additionally failed to clean up temporary file {}: {cleanup_err}",
                temp_path.display()
            )));
        }
        return Err(molten::failures::Failure::from(err));
    }
    drop(file);
    if let Err(err) = std::fs::rename(&temp_path, path) {
        if let Err(cleanup_err) = std::fs::remove_file(&temp_path)
            && cleanup_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "{err}; additionally failed to clean up temporary file {}: {cleanup_err}",
                temp_path.display()
            )));
        }
        return Err(molten::failures::Failure::from(err));
    }
    debug_assert!(path.exists());
    debug_assert!(!temp_path.exists());
    Ok(())
}

pub(super) fn current_unix_epoch_secs() -> molten::failures::Result<u64> {
    crate::app::shared::safefs::current_unix_secs()
}
