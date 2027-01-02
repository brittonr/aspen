//! Atomic disk persistence for encrypted catalogs, Raft state snapshots, and JSONL audit journals.

use std::io::Write;

#[derive(Clone)]
#[derive(Debug)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SecretCatalogFile {
    pub(crate) schema: String,
    pub(crate) catalog: molten_vault_core::SecretCatalog,
}

impl SecretCatalogFile {
    pub(crate) const fn empty() -> Self {
        Self {
            schema: String::new(),
            catalog: molten_vault_core::SecretCatalog::new(),
        }
    }

    pub(crate) fn with_catalog(catalog: molten_vault_core::SecretCatalog) -> Self {
        Self {
            schema: String::from(super::VAULT_CATALOG_SCHEMA),
            catalog,
        }
    }
}

pub(crate) fn load_catalog_if_present(
    path: &std::path::Path,
) -> core::result::Result<molten_vault_core::SecretCatalog, String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("vault catalog path {} must not be a symlink", path.display()));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SecretCatalogFile::empty().catalog);
        }
        Err(err) => {
            return Err(format!("cannot inspect vault catalog {}: {err}", path.display()));
        }
    }
    let bytes = super::files::read_bounded_regular_file(path, super::MAX_VAULT_CATALOG_BYTES)?;
    decode_and_validate_catalog(&bytes, path)
}

pub(crate) fn decode_and_validate_catalog(
    bytes: &[u8],
    label: &std::path::Path,
) -> core::result::Result<molten_vault_core::SecretCatalog, String> {
    let parsed: SecretCatalogFile = serde_json::from_slice(bytes)
        .map_err(|err| format!("vault catalog {} is malformed: {err}", label.display()))?;
    if parsed.schema != super::VAULT_CATALOG_SCHEMA {
        return Err(format!("vault catalog {} schema must be `{}`", label.display(), super::VAULT_CATALOG_SCHEMA));
    }
    parsed
        .catalog
        .validate()
        .map_err(|err| format!("vault catalog {} failed validation: {err}", label.display()))?;
    Ok(parsed.catalog)
}

pub(crate) fn persist_catalog_atomic(
    path: &std::path::Path,
    catalog: &molten_vault_core::SecretCatalog,
    seq: u64,
) -> core::result::Result<(), String> {
    let wrapper = SecretCatalogFile::with_catalog(catalog.clone());
    let encoded = serde_json::to_vec(&wrapper).map_err(|err| format!("failed to serialize vault catalog: {err}"))?;
    if (encoded.len() as u64) > super::MAX_VAULT_CATALOG_BYTES {
        return Err(format!("vault catalog exceeds {}-byte bound", super::MAX_VAULT_CATALOG_BYTES));
    }
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|err| format!("cannot create vault catalog parent {}: {err}", parent.display()))?;
    let leaf = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("vault catalog path {} has invalid file name", path.display()))?;
    let temp_path = parent.join(format!(".{leaf}.tmp.{}.{seq}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .map_err(|err| format!("cannot create staged vault catalog {}: {err}", temp_path.display()))?;
    if let Err(err) = file.write_all(&encoded).and_then(|()| file.sync_all()) {
        drop(file);
        return Err(cleanup_staged_temp_file("cannot write staged vault catalog", &temp_path, &temp_path, &err));
    }
    drop(file);
    if let Err(err) = std::fs::rename(&temp_path, path) {
        return Err(cleanup_staged_temp_file("cannot publish vault catalog", path, &temp_path, &err));
    }
    debug_assert!((encoded.len() as u64) <= super::MAX_VAULT_CATALOG_BYTES);
    debug_assert!(path.exists());
    Ok(())
}

fn cleanup_staged_temp_file(
    context: &str,
    target: &std::path::Path,
    temp_path: &std::path::Path,
    err: &std::io::Error,
) -> String {
    match std::fs::remove_file(temp_path) {
        Ok(()) => format!("{context} {}: {err}", target.display()),
        Err(cleanup_err) => format!("{context} {}: {err} (staged cleanup failed: {cleanup_err})", target.display()),
    }
}

pub(crate) fn load_state_machine_if_present(
    state_path: &std::path::Path,
    catalog_path: &std::path::Path,
) -> core::result::Result<molten_vault_core::CatalogStateMachine, String> {
    match std::fs::symlink_metadata(state_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("vault state path {} must not be a symlink", state_path.display()));
            }
            let bytes = super::files::read_bounded_regular_file(state_path, super::MAX_VAULT_CATALOG_BYTES)?;
            let snapshot: molten_vault_core::CatalogSnapshot = serde_json::from_slice(&bytes)
                .map_err(|err| format!("vault state {} is malformed: {err}", state_path.display()))?;
            molten_vault_core::CatalogStateMachine::restore(snapshot)
                .map_err(|err| format!("vault state {} failed verification: {err}", state_path.display()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let catalog = load_catalog_if_present(catalog_path)?;
            molten_vault_core::CatalogStateMachine::from_catalog(
                catalog,
                molten_vault_core::ThresholdCustodyPolicy::default_two_of_four(),
            )
            .map_err(|err| format!("cannot initialize vault state machine from catalog: {err}"))
        }
        Err(err) => Err(format!("cannot inspect vault state {}: {err}", state_path.display())),
    }
}

pub(crate) fn persist_state_machine_atomic(
    path: &std::path::Path,
    state_machine: &molten_vault_core::CatalogStateMachine,
    seq: u64,
) -> core::result::Result<(), String> {
    let snapshot = state_machine.snapshot();
    let encoded = serde_json::to_vec(&snapshot).map_err(|err| format!("failed to serialize vault state: {err}"))?;
    if (encoded.len() as u64) > super::MAX_VAULT_CATALOG_BYTES {
        return Err(format!("vault state snapshot exceeds {}-byte bound", super::MAX_VAULT_CATALOG_BYTES));
    }
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|err| format!("cannot create vault state parent {}: {err}", parent.display()))?;
    let leaf = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("vault state path {} has invalid file name", path.display()))?;
    let temp_path = parent.join(format!(".{leaf}.tmp.{}.{seq}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .map_err(|err| format!("cannot create staged vault state {}: {err}", temp_path.display()))?;
    if let Err(err) = file.write_all(&encoded).and_then(|()| file.sync_all()) {
        drop(file);
        return Err(cleanup_staged_temp_file("cannot write staged vault state", &temp_path, &temp_path, &err));
    }
    drop(file);
    if let Err(err) = std::fs::rename(&temp_path, path) {
        return Err(cleanup_staged_temp_file("cannot publish vault state", path, &temp_path, &err));
    }
    debug_assert!((encoded.len() as u64) <= super::MAX_VAULT_CATALOG_BYTES);
    debug_assert!(path.exists());
    Ok(())
}

pub(crate) fn append_audit_event_durable(
    audit_path: &std::path::Path,
    event: &molten_vault_core::SecretAuditEvent,
) -> core::result::Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(audit_path)
        && meta.file_type().is_symlink()
    {
        return Err(format!("vault audit log {} must not be a symlink", audit_path.display()));
    }
    let mut line = serde_json::to_vec(event).map_err(|err| format!("cannot serialize vault audit event: {err}"))?;
    line.push(b'\n');
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(audit_path)
        .map_err(|err| format!("cannot open vault audit log {}: {err}", audit_path.display()))?;
    file.write_all(&line)
        .and_then(|()| file.sync_all())
        .map_err(|err| format!("cannot write vault audit log {}: {err}", audit_path.display()))?;
    debug_assert!(line.ends_with(b"\n"));
    debug_assert!(audit_path.exists());
    Ok(())
}
