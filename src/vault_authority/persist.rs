//! Atomic disk persistence and symlink-safe KEK/file loading for the Aspen Vault Authority.
//!
//! Plaintext secrets and the Cluster KEK are NEVER written to `vault-catalog.json`.

use std::io::Read;
use std::io::Write;

/// Schema identifier stored in `vault-catalog.json`.
pub const VAULT_CATALOG_SCHEMA: &str = "aspen.vault-catalog.v1";
/// Default filename for the encrypted catalog inside `--state-dir`.
pub const VAULT_CATALOG_FILENAME: &str = "vault-catalog.json";
/// Maximum serialized byte size of `vault-catalog.json` / replicated snapshot (16 MiB).
pub const MAX_VAULT_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
const MAX_KEK_FILE_BYTES: u64 = 128;

#[derive(Clone)]
#[derive(Debug)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VaultCatalogFile {
    pub(crate) schema: String,
    pub(crate) catalog: molten_vault_core::SecretCatalog,
}

impl VaultCatalogFile {
    pub(crate) const fn empty() -> Self {
        Self {
            schema: String::new(),
            catalog: molten_vault_core::SecretCatalog::new(),
        }
    }

    pub(crate) fn with_catalog(catalog: molten_vault_core::SecretCatalog) -> Self {
        Self {
            schema: String::from(VAULT_CATALOG_SCHEMA),
            catalog,
        }
    }
}

/// Generate fresh OS CSPRNG [`molten_vault_core::EnvelopeEntropy`] in the imperative shell.
///
/// # Errors
/// Returns [`molten_vault_core::SecretError::Crypto`] if OS randomness fails.
pub fn generate_envelope_entropy()
-> core::result::Result<molten_vault_core::EnvelopeEntropy, molten_vault_core::SecretError> {
    let mut dek = [0_u8; 32];
    let mut nonce = [0_u8; 12];
    let mut dek_nonce = [0_u8; 12];
    getrandom::fill(&mut dek).map_err(|_| molten_vault_core::SecretError::crypto("failed to generate random DEK"))?;
    getrandom::fill(&mut nonce)
        .map_err(|_| molten_vault_core::SecretError::crypto("failed to generate random payload nonce"))?;
    getrandom::fill(&mut dek_nonce)
        .map_err(|_| molten_vault_core::SecretError::crypto("failed to generate random DEK wrap nonce"))?;
    Ok(molten_vault_core::EnvelopeEntropy { dek, nonce, dek_nonce })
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
    let limit = max_bytes.saturating_add(1);
    let mut out = Vec::new();
    file.take(limit)
        .read_to_end(&mut out)
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    if (out.len() as u64) > max_bytes {
        zeroize::Zeroize::zeroize(&mut out);
        return Err(format!("{} exceeds {max_bytes}-byte bound", path.display()));
    }
    Ok(out)
}

/// Load a 32-byte raw or 64-char lowercase hex Cluster KEK from disk (refusing symlinks).
///
/// # Errors
/// Returns a diagnostic if the path is missing, a symlink, oversized, or invalid.
pub fn load_kek_file(path: &std::path::Path) -> core::result::Result<molten_vault_core::ClusterKek, String> {
    let mut raw = read_bounded_regular_file(path, MAX_KEK_FILE_BYTES)
        .map_err(|err| format!("cannot read vault KEK file: {err}"))?;
    let kek = molten_vault_core::ClusterKek::from_raw_or_hex(&raw)
        .map_err(|err| format!("invalid vault KEK file {}: {err}", path.display()));
    zeroize::Zeroize::zeroize(&mut raw);
    kek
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
            return Ok(VaultCatalogFile::empty().catalog);
        }
        Err(err) => {
            return Err(format!("cannot inspect vault catalog {}: {err}", path.display()));
        }
    }
    let bytes = read_bounded_regular_file(path, MAX_VAULT_CATALOG_BYTES)?;
    decode_and_validate_catalog(&bytes, path)
}

pub(crate) fn decode_and_validate_catalog(
    bytes: &[u8],
    label: &std::path::Path,
) -> core::result::Result<molten_vault_core::SecretCatalog, String> {
    let parsed: VaultCatalogFile = serde_json::from_slice(bytes)
        .map_err(|err| format!("vault catalog {} is malformed: {err}", label.display()))?;
    if parsed.schema != VAULT_CATALOG_SCHEMA {
        return Err(format!("vault catalog {} schema must be `{VAULT_CATALOG_SCHEMA}`", label.display()));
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
    let wrapper = VaultCatalogFile::with_catalog(catalog.clone());
    let encoded = serde_json::to_vec(&wrapper).map_err(|err| format!("failed to serialize vault catalog: {err}"))?;
    if (encoded.len() as u64) > MAX_VAULT_CATALOG_BYTES {
        return Err(format!("vault catalog exceeds {MAX_VAULT_CATALOG_BYTES}-byte bound"));
    }
    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => std::path::Path::new("."),
    };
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
        drop(std::fs::remove_file(&temp_path));
        return Err(format!("cannot write staged vault catalog {}: {err}", temp_path.display()));
    }
    drop(file);
    if let Err(err) = std::fs::rename(&temp_path, path) {
        drop(std::fs::remove_file(&temp_path));
        return Err(format!("cannot publish vault catalog {}: {err}", path.display()));
    }
    Ok(())
}
