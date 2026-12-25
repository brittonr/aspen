//! Atomic disk persistence and symlink-safe KEK/file loading for the Aspen Vault Authority.
//!
//! Plaintext secrets and the Cluster KEK are NEVER written to `vault-catalog.json`.

use std::io::Read;
use std::io::Write;

/// Schema identifier stored in `vault-catalog.json`.
pub const VAULT_CATALOG_SCHEMA: &str = "aspen.vault-catalog.v1";
/// Default filename for the encrypted catalog inside `--state-dir`.
pub const VAULT_CATALOG_FILENAME: &str = "vault-catalog.json";
/// Default filename for the replicated Raft state machine snapshot inside `--state-dir`.
pub const VAULT_STATE_FILENAME: &str = "vault-state.json";
/// Default filename for the durable append-only JSONL audit journal inside `--state-dir`.
pub const VAULT_AUDIT_LOG_FILENAME: &str = "vault-audit.jsonl";
/// Maximum serialized byte size of `vault-catalog.json` / replicated snapshot (16 MiB).
pub const MAX_VAULT_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
const MAX_KEK_FILE_BYTES: u64 = 128;
const MAX_KEK_SHARE_FILE_BYTES: u64 = 4_096;
const MAX_UKI_POLICY_BYTES: u64 = 1_048_576;

/// Non-secret summary emitted after splitting a Cluster KEK into Shamir share files.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitKekSummary {
    pub schema: String,
    pub threshold_k: u8,
    pub total_n: u8,
    pub commitment_blake3: String,
    pub share_files: Vec<String>,
}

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

/// Reject any secret or mutable storage path (`state_dir`, `kek_file`, `iroh_key_file`, etc.)
/// that resides inside an immutable store (`/mantle/store` or `/nix/store`), contains NUL/control
/// bytes, or resolves through an existing ancestor symlink into an immutable store.
///
/// # Errors
/// Returns a diagnostic if `path` is empty, non-UTF-8, contains NUL/control bytes, or points into
/// `/mantle/store` or `/nix/store`.
pub fn reject_immutable_store_path(path: &std::path::Path, label: &str) -> core::result::Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err(format!("{label} path must not be empty"));
    }
    let raw = path.to_str().ok_or_else(|| format!("{label} {} must be valid UTF-8", path.display()))?;
    if molten_vault_core::has_control_or_nul(raw) {
        return Err(format!("{label} {} must not contain NUL or control bytes", path.display()));
    }
    if molten_vault_core::is_immutable_store_path(raw) {
        return Err(format!("{label} {} must not reside inside an immutable store", path.display()));
    }
    let mut cursor = Some(path);
    while let Some(candidate) = cursor {
        if let Ok(canonical) = std::fs::canonicalize(candidate) {
            let canonical_str = canonical
                .to_str()
                .ok_or_else(|| format!("{label} resolved path {} must be valid UTF-8", canonical.display()))?;
            if molten_vault_core::is_immutable_store_path(canonical_str) {
                return Err(format!(
                    "{label} {} resolves inside an immutable store ({})",
                    path.display(),
                    canonical.display()
                ));
            }
            break;
        }
        cursor = candidate.parent().filter(|parent| !parent.as_os_str().is_empty());
    }
    Ok(())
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
    let opened_meta = file.metadata().map_err(|err| format!("cannot inspect opened {}: {err}", path.display()))?;
    if !opened_meta.file_type().is_file() {
        return Err(format!("{} must be a regular file", path.display()));
    }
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

/// Read up to `max_bytes` from a read-only declarative configuration file on disk.
///
/// Accepts either a direct regular file or a symlink chain (such as OnixOS/NixOS `/etc/...`
/// -> `/etc/static/...` -> `/mantle/store/...` or `/nix/store/...`) whose canonical target is a
/// regular file strictly inside `/mantle/store/` or `/nix/store/`. Symlinks targeting any path
/// outside `/mantle/store/` and `/nix/store/` (including path traversal, NUL/control bytes,
/// relative targets, `/tmp`, `/var`, or `/home`) are refused fail-closed.
///
/// # Errors
/// Returns a diagnostic if the path is missing, malformed, a symlink targeting outside
/// `/mantle/store/` and `/nix/store/`, not a regular file, or exceeds `max_bytes`.
pub fn read_bounded_declarative_config_file(
    path: &std::path::Path,
    max_bytes: u64,
) -> core::result::Result<Vec<u8>, String> {
    read_bounded_declarative_config_file_with_roots(path, max_bytes, &molten_vault_core::CANONICAL_STORE_ROOTS)
}

pub(crate) fn read_bounded_declarative_config_file_with_roots(
    path: &std::path::Path,
    max_bytes: u64,
    allowed_roots: &[&str],
) -> core::result::Result<Vec<u8>, String> {
    if path.as_os_str().is_empty() {
        return Err(String::from("declarative config path must not be empty"));
    }
    let raw_path = path
        .to_str()
        .ok_or_else(|| format!("declarative config path {} must be valid UTF-8", path.display()))?;
    if molten_vault_core::has_control_or_nul(raw_path) {
        return Err(format!("declarative config path {} must not contain NUL or control bytes", path.display()));
    }
    if path.components().any(|component| matches!(component, std::path::Component::ParentDir)) {
        return Err(format!("declarative config path {} must not contain path traversal", path.display()));
    }
    let meta = std::fs::symlink_metadata(path).map_err(|err| format!("cannot inspect {}: {err}", path.display()))?;
    if meta.file_type().is_symlink() {
        let link_target =
            std::fs::read_link(path).map_err(|err| format!("cannot read symlink {}: {err}", path.display()))?;
        let link_target_str = link_target.to_str().ok_or_else(|| {
            format!("{} symlink target {} must be valid UTF-8", path.display(), link_target.display())
        })?;
        if molten_vault_core::has_control_or_nul(link_target_str) {
            return Err(format!("{} symlink target must not contain NUL or control bytes", path.display()));
        }
        if link_target.is_absolute()
            && link_target.components().any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err(format!(
                "{} symlink target {} must not contain path traversal",
                path.display(),
                link_target.display()
            ));
        }
        let canonical =
            std::fs::canonicalize(path).map_err(|err| format!("cannot canonicalize {}: {err}", path.display()))?;
        let canonical_str = canonical
            .to_str()
            .ok_or_else(|| format!("{} symlink target {} must be valid UTF-8", path.display(), canonical.display()))?;
        molten_vault_core::validate_canonical_store_subpath_under_roots(canonical_str, allowed_roots).map_err(
            |reason| {
                format!(
                    "{} symlink target {} must reside inside /mantle/store or /nix/store ({reason})",
                    path.display(),
                    canonical.display()
                )
            },
        )?;
        return read_bounded_regular_file(&canonical, max_bytes);
    }
    read_bounded_regular_file(path, max_bytes)
}

/// Load a 32-byte raw or 64-char lowercase hex Cluster KEK from disk (refusing symlinks and
/// immutable store paths).
///
/// # Errors
/// Returns a diagnostic if the path is missing, a symlink, inside an immutable store, oversized,
/// or invalid.
pub fn load_kek_file(path: &std::path::Path) -> core::result::Result<molten_vault_core::ClusterKek, String> {
    reject_immutable_store_path(path, "vault KEK file")?;
    let mut raw = read_bounded_regular_file(path, MAX_KEK_FILE_BYTES)
        .map_err(|err| format!("cannot read vault KEK file: {err}"))?;
    let kek = molten_vault_core::ClusterKek::from_raw_or_hex(&raw)
        .map_err(|err| format!("invalid vault KEK file {}: {err}", path.display()));
    zeroize::Zeroize::zeroize(&mut raw);
    kek
}

/// Load and validate one JSON Shamir [`molten_vault_core::KekShare`] file from disk (refusing
/// symlinks, immutable store paths, and unknown fields).
///
/// # Errors
/// Returns a diagnostic if reading, parsing, or validating the share fails.
pub fn load_kek_share_file(path: &std::path::Path) -> core::result::Result<molten_vault_core::KekShare, String> {
    reject_immutable_store_path(path, "vault KEK share file")?;
    let mut raw = read_bounded_regular_file(path, MAX_KEK_SHARE_FILE_BYTES)
        .map_err(|err| format!("cannot read vault KEK share file: {err}"))?;
    let parsed: core::result::Result<molten_vault_core::KekShare, String> =
        serde_json::from_slice(&raw).map_err(|err| format!("invalid vault KEK share JSON {}: {err}", path.display()));
    zeroize::Zeroize::zeroize(&mut raw);
    let share = parsed?;
    share.validate().map_err(|err| format!("invalid vault KEK share {}: {err}", path.display()))?;
    Ok(share)
}

/// Load a `k`-of-`n` quorum of Shamir KEK share files and reconstruct the Cluster KEK strictly in
/// memory with cryptographic BLAKE3 commitment verification.
///
/// # Errors
/// Returns a diagnostic if any share file fails to load, quorum is unmet, indices duplicate, or
/// the BLAKE3 commitment check fails.
pub fn load_kek_from_shares(
    paths: &[std::path::PathBuf],
) -> core::result::Result<molten_vault_core::ClusterKek, String> {
    if paths.is_empty() {
        return Err(String::from("at least two KEK share files are required for threshold unseal"));
    }
    let mut shares = Vec::with_capacity(paths.len());
    for path in paths {
        shares.push(load_kek_share_file(path)?);
    }
    let result =
        molten_vault_core::combine_cluster_kek(&shares).map_err(|err| format!("threshold KEK unseal failed: {err}"));
    drop(shares);
    result
}

/// Split `kek` into `total_n` Shamir GF(256) shares with threshold `threshold_k` using fresh OS
/// CSPRNG entropy and write `share-1.json`..`share-<n>.json` with `0600` permissions inside
/// `out_dir`.
///
/// Refuses to overwrite existing share files and zeroizes all temporary entropy and serialized
/// share buffers immediately after writing.
///
/// # Errors
/// Returns a diagnostic if threshold parameters, OS randomness, directory checks, or file writes
/// fail.
pub fn write_kek_shares_dir(
    kek: &molten_vault_core::ClusterKek,
    threshold_k: u8,
    total_n: u8,
    out_dir: &std::path::Path,
) -> core::result::Result<SplitKekSummary, String> {
    if threshold_k < molten_vault_core::MIN_THRESHOLD_K || total_n < threshold_k {
        return Err(format!(
            "invalid threshold parameters: require 2 <= threshold ({threshold_k}) <= shares ({total_n})"
        ));
    }
    reject_immutable_store_path(out_dir, "KEK share output directory")?;
    if let Ok(meta) = std::fs::symlink_metadata(out_dir) {
        if meta.file_type().is_symlink() {
            return Err(format!("output directory {} must not be a symlink", out_dir.display()));
        }
        if !meta.file_type().is_dir() {
            return Err(format!("output path {} must be a directory", out_dir.display()));
        }
    }
    let entropy_len_u64 = molten_vault_core::required_split_entropy_bytes(threshold_k)
        .map_err(|err| format!("invalid threshold: {err}"))?;
    let entropy_len =
        usize::try_from(entropy_len_u64).map_err(|_| String::from("entropy length exceeds platform address space"))?;
    let mut entropy = zeroize::Zeroizing::new(vec![0_u8; entropy_len]);
    getrandom::fill(&mut entropy).map_err(|_| String::from("failed to generate CSPRNG entropy for KEK split"))?;

    let shares = molten_vault_core::split_kek(kek.as_bytes(), threshold_k, total_n, &entropy)
        .map_err(|err| format!("failed to split KEK: {err}"))?;
    drop(entropy);

    std::fs::create_dir_all(out_dir)
        .map_err(|err| format!("cannot create share output dir {}: {err}", out_dir.display()))?;

    let commitment_hex = shares
        .first()
        .map(molten_vault_core::KekShare::commitment_hex)
        .ok_or_else(|| String::from("split_kek produced zero shares"))?;

    let mut share_files = Vec::with_capacity(shares.len());
    for share in &shares {
        let path = out_dir.join(format!("share-{}.json", share.index));
        let mut encoded =
            serde_json::to_vec_pretty(share).map_err(|err| format!("cannot serialize share-{}: {err}", share.index))?;
        encoded.push(b'\n');

        let write_res = write_owner_only_new_file(&path, &encoded);
        zeroize::Zeroize::zeroize(&mut encoded);
        write_res?;
        share_files.push(path.display().to_string());
    }
    drop(shares);

    Ok(SplitKekSummary {
        schema: String::from(molten_vault_core::KEK_SHARE_SCHEMA),
        threshold_k,
        total_n,
        commitment_blake3: commitment_hex,
        share_files,
    })
}

fn write_owner_only_new_file(path: &std::path::Path, bytes: &[u8]) -> core::result::Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|err| format!("cannot create share file {}: {err}", path.display()))?;
    if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _removed = std::fs::remove_file(path);
        return Err(format!("cannot write share file {}: {err}", path.display()));
    }
    Ok(())
}

/// Load and validate a JSON [`molten_vault_core::ApprovedUkiPolicy`] file from disk (refusing
/// symlinks outside `/mantle/store/` and `/nix/store/`, and unknown fields).
///
/// # Errors
/// Returns a diagnostic if reading, JSON decoding, or policy validation fails.
pub fn load_uki_policy_file(
    path: &std::path::Path,
) -> core::result::Result<molten_vault_core::ApprovedUkiPolicy, String> {
    let raw = read_bounded_declarative_config_file(path, MAX_UKI_POLICY_BYTES)
        .map_err(|err| format!("cannot read UKI attestation policy file: {err}"))?;
    let policy: molten_vault_core::ApprovedUkiPolicy = serde_json::from_slice(&raw)
        .map_err(|err| format!("UKI attestation policy {} is invalid JSON: {err}", path.display()))?;
    policy
        .validate()
        .map_err(|err| format!("UKI attestation policy {} failed validation: {err}", path.display()))?;
    Ok(policy)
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

pub(crate) fn load_state_machine_if_present(
    state_path: &std::path::Path,
    catalog_path: &std::path::Path,
) -> core::result::Result<molten_vault_core::VaultStateMachine, String> {
    match std::fs::symlink_metadata(state_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("vault state path {} must not be a symlink", state_path.display()));
            }
            let bytes = read_bounded_regular_file(state_path, MAX_VAULT_CATALOG_BYTES)?;
            let snapshot: molten_vault_core::VaultSnapshot = serde_json::from_slice(&bytes)
                .map_err(|err| format!("vault state {} is malformed: {err}", state_path.display()))?;
            molten_vault_core::VaultStateMachine::restore(snapshot)
                .map_err(|err| format!("vault state {} failed verification: {err}", state_path.display()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let catalog = load_catalog_if_present(catalog_path)?;
            molten_vault_core::VaultStateMachine::from_catalog(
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
    state_machine: &molten_vault_core::VaultStateMachine,
    seq: u64,
) -> core::result::Result<(), String> {
    let snapshot = state_machine.snapshot();
    let encoded = serde_json::to_vec(&snapshot).map_err(|err| format!("failed to serialize vault state: {err}"))?;
    if (encoded.len() as u64) > MAX_VAULT_CATALOG_BYTES {
        return Err(format!("vault state snapshot exceeds {MAX_VAULT_CATALOG_BYTES}-byte bound"));
    }
    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => std::path::Path::new("."),
    };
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
        drop(std::fs::remove_file(&temp_path));
        return Err(format!("cannot write staged vault state {}: {err}", temp_path.display()));
    }
    drop(file);
    if let Err(err) = std::fs::rename(&temp_path, path) {
        drop(std::fs::remove_file(&temp_path));
        return Err(format!("cannot publish vault state {}: {err}", path.display()));
    }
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
    Ok(())
}
